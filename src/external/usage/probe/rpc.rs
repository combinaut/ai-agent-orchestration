use super::{Duration, Instant, Probe};
use crate::{Account, external::quota_probe};
use serde_json::{Value, json};

impl Probe<'_> {
    fn requests(&mut self, account: bool) -> Option<()> {
        self.send(&quota_probe::initialized())?;
        if account {
            self.send(&json!({"jsonrpc":"2.0","id":3,"method":"account/read","params":{"refreshToken":false}}))?;
        }
        self.send(&quota_probe::limits())
    }

    pub(super) fn rpc(mut self, account: Option<&mut Account>) -> Option<Value> {
        self.send(&quota_probe::initialize())?;
        let mut start = 0;
        let mut requested = false;
        let mut quota = None;
        let mut identity = None;
        while let Some(mut reply) = self.reply(&mut start) {
            match reply["id"].as_u64() {
                Some(1) if !requested => {
                    reply.get("result")?;
                    self.requests(account.is_some())?;
                    requested = true;
                }
                Some(2) if requested => {
                    quota = Some(reply.get_mut("result").map_or_default(Value::take));
                    self.deadline = self.deadline.min(Instant::now() + Duration::from_secs(1));
                }
                Some(3) if requested => {
                    identity = Some(reply.get_mut("result").map_or_default(Value::take));
                }
                _ => {}
            }
            if quota.is_some() && (account.is_none() || identity.is_some()) {
                break;
            }
        }
        let quota = quota.filter(Value::is_object);
        if let Some(profile) = account {
            profile.update_codex(
                quota.as_ref().unwrap_or(&Value::Null),
                identity.as_ref().unwrap_or(&Value::Null),
            );
        }
        quota
    }
}
