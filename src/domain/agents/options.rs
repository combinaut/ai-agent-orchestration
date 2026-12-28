use super::{Groups, Value};
pub(crate) struct Options<'a>(&'a Groups, pub &'static str);
impl<'a> Options<'a> {
    pub(crate) fn new(groups: &'a Groups, icons: &'static str) -> Self {
        Self(groups, icons)
    }
    fn value(&self, k: &str) -> &Value {
        self.0.options.get(k).unwrap_or(&Value::Null)
    }
    pub(crate) fn on(&self, k: &str) -> bool {
        self.value(k).as_bool().unwrap_or(k != "headers")
    }
    pub(crate) fn choice(&self, k: &str) -> &str {
        let (default, choices) = match k {
            "label" => ("Name", ["Tab", "Both"]),
            "icons" => (self.1, ["Text", "Off"]),
            "palette" => ("Plum", ["Herdr", "Slate"]),
            "theme" => ("System", ["Light", "Dark"]),
            "path" => ("Compact", ["Full", "Off"]),
            _ => return "",
        };
        let v = self.value(k).as_str().unwrap_or_default();
        if choices.contains(&v) || k == "icons" && v == "Font" {
            v
        } else {
            default
        }
    }
    pub(super) fn seconds(&self, k: &str) -> f64 {
        let (options, default, scale): (&[f64], _, _) = match k {
            "hold_done" => (&[6., 30., 0.], f64::INFINITY, 1.),
            "grace" => (&[2.5, 0., 1., 5.], 2.5, 1.),
            "fresh" => (&[15., 30., 60., 0., 5.], 15., 60.),
            _ => (&[480., 720., 1440., 90., 120., 240.], 480., 60.),
        };
        self.value(k)
            .as_f64()
            .filter(|v| options.contains(v))
            .unwrap_or(default)
            * scale
    }
}
