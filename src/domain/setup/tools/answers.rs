use super::{Detection, Draft, Error, TOOLS, Tool, empty, fill_defaults, setting};
pub(super) fn answer(value: &str) -> &str {
    if value == "-" { "" } else { value }
}

pub(super) fn configured_tool(draft: &Draft, tool: &Tool, configured: &str) -> bool {
    if tool.id == "codex" {
        return tool
            .models
            .iter()
            .any(|key| setting(key).is_ok_and(|s| !empty(draft.value(s))));
    }
    configured.split(',').any(|id| id == tool.id)
}
pub(super) fn models(
    draft: &Draft,
    detected: &Detection,
    first: bool,
) -> Result<[[String; 2]; TOOLS.len()], Error> {
    let mut models = std::array::from_fn(|_| [String::new(), String::new()]);
    for (i, tool) in TOOLS.iter().enumerate() {
        let [a, b] = tool.models;
        models[i] = [
            draft.value(setting(a)?).into(),
            draft.value(setting(b)?).into(),
        ];
        if tool.id == "codex"
            && models[i].iter().all(|s| empty(s))
            && !detected.codex_model.is_empty()
        {
            models[i][0].clone_from(&detected.codex_model);
            models[i][1] = tool.defaults[1].into();
        }
        fill_defaults(&mut models[i], tool);
        if !first {
            keep_saved_blanks(draft, tool, &mut models[i])?;
        }
    }
    Ok(models)
}

fn keep_saved_blanks(draft: &Draft, tool: &Tool, models: &mut [String; 2]) -> Result<(), Error> {
    for (key, model) in tool.models.into_iter().zip(models) {
        let setting = setting(key)?;
        if draft.value(setting).is_empty() && draft.note(setting).is_empty() {
            model.clear();
        }
    }
    Ok(())
}
