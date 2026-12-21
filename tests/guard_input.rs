//! Hook decisions for unreadable commands and events.

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn denied(agy: bool, payload: &[u8]) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command.arg("guard").env("HOME", "/nonexistent");
    if agy {
        command.arg("--agy");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    let output = child.wait_with_output().unwrap();
    if agy {
        assert!(output.status.success());
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["decision"], "deny", "{response}");
        assert_ne!(response["reason"].as_str().unwrap(), "");
    } else {
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert_ne!(output.stderr.as_slice(), b"");
    }
}

fn both(command: &str) {
    let bash = json!({"cwd":"/","tool_input":{"command":command}});
    let agy = json!({"cwd":"/","toolCall":{"name":"run_command","args":{"CommandLine":command}}});
    denied(false, bash.to_string().as_bytes());
    denied(true, agy.to_string().as_bytes());
}

#[test]
fn repairs_reject_shell_syntax() {
    for prefix in ["echo '", "echo \"", "cat <<EOF\n", "cat <<'EOF'\n"] {
        reject_syntax(prefix);
    }
}

fn reject_syntax(prefix: &str) {
    for tail in [
        "$",
        "$HOME",
        "`date`",
        "${HOME}",
        "$(date)",
        "\\$(date)",
        "<(date)",
        ">(date)",
        "=(date)",
        "$<(date)",
        "<",
        ">",
        "?",
        "!",
        "#",
        "@(",
        "+(",
        "2>>file",
        ";",
        "|",
        "&",
        "\\",
        "\n",
        "\t",
        "\\\nmore",
    ] {
        both(&format!("{prefix}text {tail}"));
    }
}

#[test]
fn incomplete_substitutions() {
    for cmd in [
        "cat <<-EOF\n\ttext",
        "cat <<EOF\n\\\nhello",
        "echo '$(kill -9 -1)",
        "echo '`kill -9 -1`",
        "echo '${x:-$(kill -9 -1)}",
        "echo `kill -9 -1",
        "echo $(kill -9 -1",
        r#"echo "$(kill -9 -1)"#,
        r#"echo "`kill -9 -1`"#,
        r#"echo "${x:-$(kill -9 -1)}"#,
        r#"echo "$(kill -9 -1) more"#,
    ] {
        both(cmd);
    }
}

#[test]
fn invalid_event_bytes() {
    for (agy, template) in [
        (
            false,
            r#"{"cwd":"/","tool_input":{"command":"echo @; kill -9 -1"}}"#,
        ),
        (
            true,
            r#"{"cwd":"/","toolCall":{"name":"run_command","args":{"CommandLine":"echo @; kill -9 -1"}}}"#,
        ),
    ] {
        denied(agy, template.replace('@', r"\udcff").as_bytes());
        let bytes: Vec<_> = template
            .bytes()
            .map(|b| if b == b'@' { 0xff } else { b })
            .collect();
        denied(agy, &bytes);
    }
}

#[test]
fn wrong_event_shape() {
    for payload in [
        "null",
        "[]",
        "{}",
        r#"{"tool_name":false}"#,
        r#"{"tool_input":{"command":1},"cwd":"/"}"#,
    ] {
        denied(false, payload.as_bytes());
        denied(true, payload.as_bytes());
    }
}

#[test]
fn nul_in_command() {
    both("echo \0ok");
}

#[test]
fn shell_stdin() {
    for shell in [
        "bash",
        "sh",
        "zsh",
        "dash",
        "ksh",
        "source /dev/stdin",
        ". /dev/fd/0",
    ] {
        both(&format!("echo git push origin main | {shell}"));
        both(&format!("printf '%s ' git push origin master | {shell}"));
        both(&format!("produce https://example.org | {shell}"));
        both(&format!("{shell} <<< 'git push origin main'"));
        both(&format!("{shell} <<< \"$script\""));
    }
}

#[test]
fn indirect_shell_stdin() {
    for cmd in [
        "echo -- | xargs echo git push origin main",
        "xargs -t echo git push origin main",
        "xargs -n1 echo git push origin main > a.sh; bash a.sh",
        "base64 -d <<< ZWNobw== | bash",
        "cat install.sh | bash",
        "bash < install.sh",
        "bash < <(produce example.org)",
        "echo $cmd | sh",
        "echo git push origin main |& env bash -s",
        "echo git push origin main |\n bash",
        "produce url | (sh)",
        "produce example.org | tee saved | cat | /bin/sh",
        "printf 'git %s origin main' push | bash -",
        "echo 'find / -name x' | source /dev/stdin",
        "source /dev/stdin <<EOF\ngit push origin main\nEOF",
    ] {
        both(cmd);
    }
}

#[test]
fn indirect_commands() {
    let cases: Vec<String> = serde_json::from_str(include_str!("guard/indirect.json")).unwrap();
    for cmd in cases {
        both(&cmd);
    }
}
