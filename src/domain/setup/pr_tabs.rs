use serde::Serialize;
use std::path::{Path, PathBuf};

const HOST: &str = "orch.pr_tabs";
const EXTENSION_ID: &str = include_str!("../../../chrome/pr-tabs/extension.id");

pub(crate) struct Registration {
    pub(crate) launcher: PathBuf,
    pub(crate) script: String,
    pub(crate) manifest: PathBuf,
    pub(crate) contents: Manifest,
}

#[derive(Serialize)]
pub(crate) struct Manifest {
    name: &'static str,
    description: &'static str,
    path: PathBuf,
    #[serde(rename = "type")]
    transport: &'static str,
    allowed_origins: [String; 1],
}

impl Registration {
    pub(crate) fn with_home(mut self, home: &Path) -> Result<Self, &'static str> {
        let home = home.to_str().ok_or("orch home must be UTF-8")?;
        self.script.insert_str(
            "#!/bin/sh\n".len(),
            &format!("export ORCH_HOME={}\n", quote(home)),
        );
        Ok(self)
    }

    pub(crate) fn plan(
        chrome_dir: &Path,
        launcher: PathBuf,
        orch: &Path,
        path: &str,
        config: Option<&Path>,
    ) -> Result<Self, &'static str> {
        if [chrome_dir, &launcher, orch]
            .iter()
            .any(|p| !p.is_absolute())
        {
            return Err("Chrome directory, launcher and orch executable paths must be absolute");
        }
        if launcher == orch {
            return Err("Chrome launcher and orch executable paths must differ");
        }
        let manifest = chrome_dir
            .join("NativeMessagingHosts")
            .join(format!("{HOST}.json"));
        if launcher == manifest || orch == manifest {
            return Err("Chrome launcher and executable must differ from the manifest path");
        }
        launcher
            .to_str()
            .ok_or("Chrome launcher path must be UTF-8")?;
        let script = script(orch, path, config)?;
        Ok(Self {
            contents: Manifest::new(launcher.clone())?,
            launcher,
            script,
            manifest,
        })
    }
}

fn origin() -> Result<String, &'static str> {
    let id = EXTENSION_ID.trim();
    if id.len() != 32 || !id.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
        return Err("invalid Chrome PR tabs extension ID");
    }
    Ok(format!("chrome-extension://{id}/"))
}

fn script(orch: &Path, path: &str, config: Option<&Path>) -> Result<String, &'static str> {
    let orch = orch.to_str().ok_or("orch executable path must be UTF-8")?;
    let config = config
        .map(|p| p.to_str().ok_or("settings path must be UTF-8"))
        .transpose()?;
    let export = config.map_or_else(String::new, |p| {
        format!("export ORCH_CONFIG={}\n", quote(p))
    });
    Ok(format!(
        "#!/bin/sh\nexport PATH={}\n{export}exec {} pr-tabs host\n",
        quote(path),
        quote(orch)
    ))
}

fn quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "'\\''"))
}

impl Manifest {
    pub(super) fn new(path: PathBuf) -> Result<Self, &'static str> {
        Ok(Self {
            name: HOST,
            description: "gh access for the PR tabs extension",
            path,
            transport: "stdio",
            allowed_origins: [origin()?],
        })
    }
}
