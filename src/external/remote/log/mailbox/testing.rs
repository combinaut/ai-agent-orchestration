use super::*;
impl Log {
    pub(in crate::external::remote) fn send(
        &self,
        device: DeviceId,
        body: &ChatSend,
        now: i64,
        target: impl FnOnce() -> std::result::Result<u64, Code>,
    ) -> std::result::Result<ChatSent, Code> {
        self.submit(device, body, now, target).map_err(|e| match e {
            Refusal::Status(code) => code,
            Refusal::Missing(_) => Code::CONFLICT,
        })
    }
}
