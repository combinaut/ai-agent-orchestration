use super::*;

#[test]
fn herdr_path_keeps_default_or_expands_home() {
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", tmp.path().join("herdr")).unwrap();
    for path in ["~/herdr", "$HOME/herdr", " ~/herdr ", ""] {
        let mut app = wizard();
        app.form.detected.home = tmp.path().to_owned();
        let index = app.questions().len() - 2;
        app.visit(Stage::Ask(index));
        app.ready = true;
        let mut input = vec![Key::Char('x'), Key::Backspace];
        input.extend(path.chars().map(Key::Char));
        input.push(Key::Enter);
        keys(&mut app, &input);
        assert!(app.stage == Stage::Ask(index + 1), "{path}: {}", app.error);
        if !path.is_empty() {
            assert_eq!(
                app.form.fields[1].text,
                tmp.path().join("herdr").to_str().unwrap()
            );
        }
    }
}
