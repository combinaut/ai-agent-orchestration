use super::{Duration, Instant, Session, font::Font, io, publish};
use crate::{domain::agents::Options, tui::sidebar::Renderer};
use std::io::Write;
#[derive(Default)]
struct Frame {
    renderer: Renderer,
    font: Font,
    order: f64,
    refresh: f64,
    ready: bool,
    disconnected: Option<f64>,
}
impl Session {
    fn log(&self, error: &io::Error) {
        let msg = format!("{:?}: {error}", error.kind())
            .chars()
            .take(1024)
            .collect::<String>();
        if let Err(e) = publish::write(&self.path.with_extension("error"), &msg) {
            eprintln!("{e}");
        }
    }
    pub(super) fn frames(&self, generation: &str) -> io::Result<()> {
        let mut state = Frame::default();
        let start = Instant::now();
        while publish::optional(&self.path.with_extension("renderer"))? == generation {
            let now = start.elapsed().as_secs_f64();
            let wait = match state.tick(self, now) {
                Ok(delay) => {
                    state.success()?;
                    delay
                }
                Err(e) => state.failure(self, &e, now),
            };
            if wait.is_zero() {
                break;
            }
            std::thread::sleep(wait);
        }
        Ok(())
    }
}
impl Frame {
    fn tick(&mut self, s: &Session, now: f64) -> io::Result<Duration> {
        let start = Instant::now();
        if now >= self.order {
            s.apply(0)?;
            self.order = now + 5.;
        }
        let (data, groups) = s.load()?;
        let choice = match groups.options.get("icons").and_then(|v| v.as_str()) {
            Some("Font" | "Text" | "Off") => "Text",
            _ => self.font.detect(now, &s.home),
        };
        let o = Options::new(&groups, choice);
        for update in self.renderer.paint(&data, &groups, &o, now) {
            if start.elapsed() >= Duration::from_secs(4) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            s.call(update.method, &update.params)?;
        }
        if now >= self.refresh {
            self.refresh = now + 1.;
            if let Err(e) = s.tabbar(&data, &o) {
                s.log(&e);
            }
        }
        Ok(Duration::from_millis(if self.renderer.animated {
            200
        } else {
            1000
        }))
    }
    fn success(&mut self) -> io::Result<()> {
        self.disconnected = None;
        if !self.ready {
            let mut output = io::stdout().lock();
            output.write_all(b"1")?;
            output.flush()?;
            self.ready = true;
        }
        Ok(())
    }
    fn failure(&mut self, s: &Session, e: &io::Error, now: f64) -> Duration {
        let msg = e.to_string();
        if [
            "plugin_disabled",
            "plugin_not_found",
            "server is shutting down",
        ]
        .iter()
        .any(|code| msg.contains(code))
        {
            return Duration::ZERO;
        }
        if matches!(
            e.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
        ) {
            if self.disconnected.is_none() {
                s.log(e);
            }
            if now - *self.disconnected.get_or_insert(now) >= 30. {
                return Duration::ZERO;
            }
            return Duration::from_secs(1);
        }
        s.log(e);
        Duration::from_secs(if self.ready { 5 } else { 1 })
    }
}
