use super::{Result, architect, cases, close, coordinator, env, json, restricted, signal};

pub(super) fn fake() -> Result {
    restricted::check_environment()?;
    let args: Vec<_> = env::args().skip(1).collect();
    cases::record_call(&args)?;
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        words if env::var_os("ARCHITECT_CASE").is_some() => architect::fake(words),
        words if env::var_os("START_CASE").is_some() => return coordinator::fake(words),
        ["workspace", "list"] => {
            json!({"workspaces":[{"workspace_id":"w","tokens":{"owner":"a"}},{"workspace_id":"a"}]})
        }
        ["pane", "list"] => {
            json!({"panes":[{"pane_id":"p","workspace_id":"w","agent":"codex"},{"pane_id":"q","workspace_id":"a"}]})
        }
        ["pane", "process-info", "--pane", pane] => {
            let processes = signal::foreground(pane)?;
            json!({"process_info":{"shell_pid":99_999_999,"pane_id":pane,"foreground_processes":processes}})
        }
        ["pane", "get", _] => {
            json!({"pane":{"cwd":env::var("PANE_DIR").or_else(|_|env::var("HOME"))?}})
        }
        ["agent", "start", ..] => {
            cases::trust_at_start(&words)?;
            if env::var_os("ARGV").is_some() {
                println!("{}", json!(args));
            } else {
                println!("{}", args.join(" "));
            }
            return Ok(());
        }
        _ => close::fake(&words)?,
    };
    println!("{}", json!({"result":result}));
    Ok(())
}
