use super::*;
use serde_json::json;

struct Fake {
    target: Value,
    owner: &'static str,
}
impl Herdr for Fake {
    fn query(&self, args: &[&str]) -> Result<Value> {
        match args {
            ["agent", "get", "a"] => Ok(
                json!({"agent":{"name":"lead","workspace_id":"team","tokens":{"role":"architect"}}}),
            ),
            ["agent", "get", "p"] => Ok(json!({"agent":self.target})),
            ["workspace", "get", "work"] => {
                Ok(json!({"workspace":{"tokens":{"owner":self.owner}}}))
            }
            _ => Err(Error::Invalid("unexpected query")),
        }
    }
    fn run(&self, _: &[String]) -> Result<()> {
        panic!()
    }
}

#[test]
fn ownership() {
    let mut fake = Fake {
        target: json!({"workspace_id":"work","name":"job","terminal_title_stripped":"Architect::lead status"}),
        owner: "team",
    };
    assert!(facts(&fake, "p", "a", "team").is_ok());
    assert!(facts(&fake, "a", "a", "team").is_err());
    fake.owner = "other";
    assert!(facts(&fake, "p", "a", "team").is_err());
    fake.owner = "team";
    fake.target["name"] = "Architect::x".into();
    assert!(facts(&fake, "p", "a", "team").is_err());
    fake.target["name"] = "job".into();
    fake.target["tokens"] = json!({"role":"coordinator"});
    assert!(facts(&fake, "p", "a", "team").is_err());
}

#[test]
fn history() {
    let mut text = String::from("# Head\n## Closed workers\ncomment\n\n## Next\n- keep\n");
    for i in 0..12 {
        text = append(&text, &format!("- {i}"));
    }
    assert!(text.starts_with("# Head\n## Closed workers\ncomment\n- 2\n"));
    assert!(text.ends_with("- 11\n\n## Next\n- keep\n"));
    assert_eq!(append("x\n", "- a"), "x\n\n## Closed workers\n- a\n");
}
