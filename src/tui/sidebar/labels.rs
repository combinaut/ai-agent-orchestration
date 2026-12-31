use crate::domain::agents::Options;
pub(super) use crate::domain::agents::label::Label;
use std::collections::HashMap;

pub(crate) fn order_labels(
    data: &super::Snapshot,
    groups: &super::Groups,
) -> HashMap<String, String> {
    let mut index = super::Index::new(data, groups);
    let defaults = super::Groups::default();
    let options = Options::new(groups, "Text");
    let options = if options.choice("label") == "Tab" {
        Options::new(&defaults, "Text")
    } else {
        options
    };
    let mut names = HashMap::new();
    for (i, agent) in data.agents.iter().enumerate() {
        let row = index.info(i, agent, "", 0.);
        if !row.worker() {
            names
                .entry(row.owner.to_owned())
                .or_insert_with(|| row.label(&index.names, &options));
        }
    }
    names
}

pub(crate) fn sample(o: &Options) -> String {
    Label {
        agent: &serde_json::json!({"title":"Worker::Search"}),
        tab: "Index",
        pane: "",
        workspace: "Docs",
        worker: true,
    }
    .render(o)
}
