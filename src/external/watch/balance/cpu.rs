use super::{BTreeMap, Path, output, read};
#[derive(Default)]
pub(super) struct Sample {
    uptime: f64,
    hz: f64,
    pub ticks: BTreeMap<String, i64>,
}
impl Sample {
    pub(super) fn new() -> Option<Self> {
        if cfg!(target_os = "macos") {
            return Some(Self::default());
        }
        let uptime = read(Path::new("/proc/uptime"), 128)
            .ok()?
            .split_whitespace()
            .next()?
            .parse::<f64>()
            .ok()?;
        let hz = output("getconf", &["CLK_TCK"])
            .ok()?
            .trim()
            .parse::<f64>()
            .ok()?;
        let ticks = BTreeMap::from([(
            "cpu:uptime".into(),
            i64::try_from(
                std::time::Duration::try_from_secs_f64(uptime)
                    .ok()?
                    .as_millis(),
            )
            .ok()?,
        )]);
        (hz > 0.).then_some(Self { uptime, hz, ticks })
    }
    pub(super) fn measure(&mut self, pid: &str, old: &BTreeMap<String, i64>) -> Option<f64> {
        let counters = read(Path::new(&format!("/proc/{pid}/stat")), 65536).ok()?;
        let fields = counters
            .rsplit_once(") ")?
            .1
            .split_whitespace()
            .collect::<Vec<_>>();
        let number = |i: usize| fields.get(i)?.parse::<i64>().ok();
        let ticks = number(11)?.checked_add(number(12)?)?;
        let start = number(19)?;
        let key = format!("cpu:{pid}:{start}");
        if self.ticks.len() > 4096 {
            return None;
        }
        self.ticks.insert(key.clone(), ticks);
        let elapsed = self.uptime
            - std::time::Duration::from_millis(
                old.get("cpu:uptime")
                    .copied()
                    .unwrap_or_default()
                    .unsigned_abs(),
            )
            .as_secs_f64();
        Some(cpu(
            ticks,
            old.get(&key).copied(),
            elapsed,
            self.hz,
            self.uptime - seconds(start) / self.hz,
        ))
    }
}
fn seconds(ticks: i64) -> f64 {
    std::time::Duration::from_secs(ticks.unsigned_abs()).as_secs_f64()
}
fn cpu(ticks: i64, old: Option<i64>, elapsed: f64, hz: f64, age: f64) -> f64 {
    if let Some(base) = old.filter(|t| *t <= ticks && elapsed > 0.) {
        return 100. * seconds(ticks - base) / hz / elapsed;
    }
    100. * seconds(ticks) / hz / age.max(1. / hz)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delta_and_restart() {
        assert!((cpu(230, Some(30), 2., 100., 10.) - 100.).abs() < 0.001);
        assert!((cpu(20, Some(30), 2., 100., 10.) - 2.).abs() < 0.001);
    }
}
