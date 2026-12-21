use super::{
    Outcome, fail, git_text,
    publication::{compare, paths, publish},
    root,
    runner::Pool,
    slices, tree,
};
use crate::{
    domain::reviews::{
        gate::Pr,
        sweep::{discussion, jobs::Brief, report},
    },
    external::{
        github::{Client, now},
        reviews::{Read, approval::rows, records},
    },
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
pub(crate) struct Options {
    pub pr: String,
    pub head: String,
    pub base_ref: String,
    pub runtime: Option<String>,
    pub model: Option<String>,
    pub concurrency: usize,
    pub agent_timeout: u64,
    pub timeout: u64,
    pub max_slices: usize,
    pub record: Option<PathBuf>,
    pub no_comment: bool,
    pub no_transcripts: bool,
}
pub(crate) fn execute(options: &Options) -> Outcome<()> {
    let output = options
        .record
        .as_ref()
        .map(std::path::absolute)
        .transpose()
        .map_err(fail)?;
    root()?;
    options.validate()?;
    let pr = Pr::parse(&options.pr).map_err(|_| {
        fail(format!(
            "--pr '{}' is not a GitHub pull request URL",
            options.pr
        ))
    })?;
    let paths = paths(&pr, &options.head, output)?;
    let client = Client::new().map_err(fail)?;
    let result = options.sweep(&client, &pr).and_then(|record| {
        publish(
            &client,
            &paths,
            &record,
            (!options.no_comment).then_some(&pr),
        )
    });
    let signal = client.cancel.load(Ordering::Acquire);
    if signal != 0 {
        return Err((128 + u8::try_from(signal).unwrap_or(1), String::new()));
    }
    result
}
impl Options {
    fn sweep(&self, client: &Client, pr: &Pr) -> Outcome<Value> {
        let session = self.session()?;
        let (runtime, model) = self.models()?;
        let base =
            git_text(&["merge-base", "--end-of-options", "HEAD", &self.base_ref]).map_err(fail)?;
        let base = base.trim();
        let (data, context, claims) = self.history(client, pr)?;
        let slices = self.plan(base)?;
        let count = slices.len();
        let folder = super::diffs::write(&slices, base, &self.head)?;
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(fail)?;
        let nonce = hex::encode(bytes);
        let binding = json!({"worker_session":session,"nonce":nonce,"pr":self.pr,"head":self.head,"base":base});
        let brief = brief(binding, folder.path())?;
        let before = tree()?;
        let pool = self.pool(client, &runtime, &model, folder.path(), count)?;
        let jobs = brief.sweep(&slices, &data);
        let swept = pool.run(&jobs)?;
        compare(&before, "sweep agents")?;
        println!("SWEPT {} agents", jobs.len());
        let found = report::distinct(&swept);
        let checked = pool.run(&brief.validators(&found, &context).map_err(fail)?)?;
        compare(&before, "validators")?;
        pool.check().map_err(fail)?;
        let mut record = json!({
            "head":self.head, "base":base, "clean":true, "mode":"agents",
            "slices":count, "tool":"orch-sweep", "run_nonce":nonce, "version":1,
            "pr":self.pr, "runtime":runtime, "model":model, "kind":"full",
            "tree":before, "plan":slices, "pr_text":1, "deviation":null
        });
        report::finish(&mut record, &swept, &checked, found, &claims).map_err(fail)?;
        Ok(record)
    }
    fn plan(&self, base: &str) -> Outcome<Vec<super::Slice>> {
        let slices = slices(base, &self.head)?;
        let count = slices.len();
        if count == 0 {
            return Err(fail(format!("no changes between {base} and {}", self.head)));
        }
        let files: usize = slices.iter().map(|s| s.files.len()).sum();
        println!("PLAN {count} slices, {files} files");
        if count > self.max_slices {
            return Err((
                3,
                format!(
                    "{count} slices; the limit is {}; split the PR or set --max-slices (at most 50)",
                    self.max_slices
                ),
            ));
        }
        Ok(slices)
    }
    fn pool<'a>(
        &self,
        client: &'a Client,
        runtime: &'a str,
        model: &'a str,
        folder: &'a std::path::Path,
        count: usize,
    ) -> Outcome<Pool<'a>> {
        Ok(Pool {
            runtime,
            model,
            folder,
            concurrency: self.concurrency,
            timeout: Duration::from_secs(self.agent_timeout),
            deadline: Instant::now()
                .checked_add(Duration::from_secs(self.timeout))
                .ok_or_else(|| fail("invalid timeout"))?,
            retries: count.into(),
            signal: &client.cancel,
            failed: false.into(),
        })
    }
    fn session(&self) -> Outcome<Option<String>> {
        Ok(match records::worker() {
            Ok(id) => Some(id.session),
            Err(_) if self.no_transcripts => None,
            Err(e) => {
                return Err(fail(format!(
                    "worker session unavailable: {e}; --no-transcripts is CI attestation only"
                )));
            }
        })
    }
    fn history(&self, client: &Client, pr: &Pr) -> Outcome<(Value, String, discussion::Claims)> {
        let api = Read {
            client,
            deadline: now().after(180.),
        };
        let data = api
            .json(&["api", &format!("repos/{}/pulls/{}", pr.repo, pr.number)])
            .map_err(fail)?;

        let remote = |kind: &str, what: &str| -> Outcome<Vec<Value>> {
            let pages = api
                .pages(&format!("repos/{}/{kind}/{}/{what}", pr.repo, pr.number))
                .map_err(fail)?;
            Ok(rows(&pages).cloned().collect())
        };
        let comments = remote("issues", "comments")?;
        let threads = remote("pulls", "comments")?;
        let reviews = remote("pulls", "reviews")?;
        Ok((
            data.clone(),
            discussion::context(&data, &comments, &threads, &reviews),
            discussion::claims(&self.pr, &data, &comments, &reviews),
        ))
    }
}

fn brief(binding: Value, path: &std::path::Path) -> Outcome<Brief<'_>> {
    Ok(Brief {
        binding,
        folder: path
            .to_str()
            .ok_or_else(|| fail("invalid temporary path"))?,
        big: super::diffs::big()?,
    })
}
