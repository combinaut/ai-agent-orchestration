use super::*;
use config::Settings;
use hooks::Change;
use serde_json::json;

fn fixture() -> Facts {
    Facts {
        layout: Layout {
            home: "/home/me".into(),
            repo: "/kit".into(),
            codex: "/custom".into(),
            ..Layout::default()
        },
        settings: Settings::parse("/home/me/.claude/orchestration.toml".into(), "").unwrap(),
        instructions: Instructions {
            snippet: "start\nbody\nend\n".into(),
            ..Instructions::default()
        },
        ..Facts::default()
    }
}

fn link(target: &str) -> Entry {
    Entry::Link {
        target: target.into(),
        resolved: Some(target.into()),
        content: None,
    }
}

fn refused(f: &Facts) -> bool {
    matches!(plan(f).as_slice(), [Action::Refuse(_)])
}

#[test]
fn local_work_blocks_all_changes() {
    for checkout in [Checkout::Dirty, Checkout::Unpublished, Checkout::NoUpstream] {
        assert!(refused(&Facts {
            checkout,
            ..fixture()
        }));
    }
    assert!(refused(&Facts {
        lock: Some(23),
        ..fixture()
    }));
}

#[test]
fn links_only_requires_manifest_and_skips_settings() {
    let mut f = Facts {
        links_only: true,
        ..fixture()
    };
    assert!(refused(&f));
    f.manifest = Some(BTreeSet::new());
    let actions = plan(&f);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, Action::Merge(..) | Action::Register(_)))
    );
    assert!(!actions.contains(&Action::Write(f.settings.path.clone())));
    assert!(!actions.contains(&Action::Write(f.layout.claude().join("CLAUDE.md"))));
    assert!(actions.contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn foreign_shared_skill_survives() {
    let mut f = fixture();
    f.inventory.skills.push("demo".into());
    let path = f.layout.home.join(".agents/skills/demo");
    for entry in [Entry::Directory, link("/foreign")] {
        f.entries.insert(path.clone(), entry);
        assert!(!plan(&f).contains(&Action::Backup(path.clone())));
    }
    f.entries.insert(path.clone(), link("/kit/obsolete"));
    let actions = plan(&f);
    assert!(actions.windows(2).any(|pair| pair
        == [
            Action::Backup(path.clone()),
            Action::Link(path.clone(), "/kit/skills/demo".into())
        ]));
}

#[test]
fn only_owned_stale_links_are_removed() {
    let mut f = fixture();
    let old = f.layout.claude().join("coordinator/test.py");
    let other = f.layout.claude().join("coordinator/mine");
    f.manifest = Some(BTreeSet::from([old.clone(), other.clone()]));
    f.entries
        .insert(old.clone(), link("/kit/coordinator/test.py"));
    f.entries.insert(other.clone(), link("/other/test.py"));
    let actions = plan(&f);
    assert!(actions.contains(&Action::Remove(old)));
    assert!(!actions.contains(&Action::Remove(other)));
}

#[test]
fn coordinator_parent_is_replaced_once() {
    let mut f = fixture();
    let dir = f.layout.claude().join("coordinator");
    f.entries.insert(dir.clone(), link("/kit/coordinator"));
    f.inventory
        .sources
        .push((Destination::Claude, "coordinator/item".into()));
    let actions = plan(&f);
    assert_eq!(
        actions
            .iter()
            .filter(|a| a == &&Action::Backup(dir.clone()))
            .count(),
        1
    );
    assert!(actions.contains(&Action::Directory(dir)));
}

#[test]
fn migration_uses_free_backup_and_splits_repos() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(
            &f.layout.home,
            &old,
            "ORCH_PR_AUTHOR=\"me\"\nORCH_BIG_REPO_REMOTES=acme/web",
        )
        .unwrap();
    f.entries
        .insert(old.with_extension("env.bak"), Entry::File(String::new()));
    let actions = plan(&f);
    assert!(
        actions.contains(&Action::Write(
            f.layout
                .claude()
                .join("orchestration-repo-snippets/acme/web.toml")
        ))
    );
    assert!(actions.contains(&Action::Move(old.clone(), old.with_extension("env.bak.1"))));
    assert!(f.settings.families.author);
}

#[test]
fn personal_config_is_seeded_and_retired_keys_dropped() {
    let parse = |text| Settings::parse("test.toml".into(), text);
    assert!(parse("guard.big_repo=true").is_err());
    assert!(parse("install.env='invalid'").is_err());
    assert!(
        parse("statusline.blocks=[]\ninstall.radar_path='old'")
            .unwrap()
            .needs_write
    );
    assert!(parse("watchers.service='true'").is_err());
    assert!(
        parse("statusline.blocks=[]\npr_tabs.topics=[]")
            .unwrap()
            .needs_write
    );
    assert!(!parse("statusline.blocks=[]").unwrap().needs_write);
    assert!(parse("").unwrap().needs_write);
}

fn merges(value: &serde_json::Value) -> Vec<Action> {
    let mut f = fixture();
    f.entries.insert(
        f.layout.claude().join("settings.json"),
        Entry::File(value.to_string()),
    );
    let mut actions = vec![];
    hooks::merge(&f, &mut actions);
    actions
}

#[test]
fn personal_status_and_allow_entries_survive() {
    let actions = merges(
        &json!({"statusLine":{"command":"mine"},"permissions":{"allow":["mine","Bash(heavy-slot stop *)"]}}),
    );
    assert!(matches!(
        actions.as_slice(),
        [
            Action::Backup(_),
            Action::Merge(_, Change::Session),
            Action::Merge(_, Change::Guard(_)),
            Action::Merge(_, Change::Allow(_)),
            Action::Merge(_, Change::Allow(_))
        ]
    ));
}

#[test]
fn unsupported_hook_shapes_are_untouched() {
    for v in [
        json!({"hooks":[]}),
        json!({"hooks":{"SessionStart":[2]}}),
        json!({"hooks":{"PreToolUse":[{"matcher":4}]}}),
    ] {
        assert_eq!(merges(&v), Vec::<Action>::new());
    }
    assert!(
        !merges(&json!({"permissions":{"allow":1}}))
            .iter()
            .any(|a| matches!(a, Action::Merge(_, Change::Allow(_))))
    );
}

fn refreshes_guard(matcher: &str) -> bool {
    let hook = json!({"command":"python3 ~/.claude/hooks/guard-bash.py"});
    let group = json!({"matcher":matcher,"hooks":[hook]});
    let actions = merges(&json!({"hooks":{"PreToolUse":[group]}}));
    actions
        .iter()
        .any(|a| matches!(a, Action::Merge(_, Change::RefreshGuard(_))))
}

#[test]
fn legacy_guard_refreshes_only_for_bash() {
    for matcher in ["Bash", "^Bash$", "Read,Bash", "Read", "*"] {
        assert_eq!(refreshes_guard(matcher), matcher != "Read", "{matcher}");
    }
}

#[test]
fn malformed_or_current_markers_are_preserved() {
    let mut f = fixture();
    let p = f.layout.claude().join("CLAUDE.md");
    for text in [
        "start\n",
        "end\nstart\n",
        "start\r\nbody\r\nend\r\n",
        "start\nstart\nend\n",
    ] {
        f.entries.insert(p.clone(), Entry::File(text.into()));
        assert!(!plan(&f).contains(&Action::Write(p.clone())));
    }
    f.entries.insert(
        p.clone(),
        Entry::File("before\nstart\nold\nend\nafter".into()),
    );
    assert!(plan(&f).contains(&Action::Write(p)));
}

#[test]
fn scoped_rules_stay_private() {
    let mut f = fixture();
    let rule = f.layout.claude().join("rules/demo.md");
    let dest = f.layout.plugin().join("rules/claude-demo.md");
    f.instructions
        .rules
        .insert(rule.clone(), "---\npaths: foo\n---\n".into());
    assert!(!plan(&f).contains(&Action::Write(dest.clone())));
    f.instructions
        .rules
        .insert(rule, "---\nmeta:\n  paths: foo\n---\n".into());
    assert!(plan(&f).contains(&Action::Write(dest)));
    f.instructions
        .unsafe_rules
        .insert(f.layout.codex.join("AGENTS.md"));
    assert!(!plan(&f).contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

fn service_fixture() -> Facts {
    let mut f = fixture();
    f.settings.services = true;
    f.settings.families.usage = false;
    f.inventory.sources = [
        "linux/context",
        "macos/context",
        "linux/coord-audit",
        "linux/coord-pulls",
        "linux/coord-usage",
    ]
    .into_iter()
    .map(|suffix| {
        (
            Destination::Claude,
            format!("coordinator/watchers/service/{suffix}.service.template").into(),
        )
    })
    .collect();
    f.inventory.sources.push((
        Destination::Claude,
        "coordinator/service/linux/map.timer.template".into(),
    ));
    f.units.services.insert("old".into(), true);
    f
}

#[test]
fn registrations_follow_platform_and_families() {
    let mut f = service_fixture();
    let mut actions = vec![];
    services::sync(&f, &mut actions);
    assert!(matches!(
        actions.as_slice(),
        [
            Action::Stop(_),
            Action::Remove(_),
            Action::Write(_),
            Action::Register(_),
            Action::Write(_)
        ]
    ));
    f.settings.families.author = true;
    f.settings.families.usage = true;
    f.settings.families.legacy = true;
    assert_eq!(
        plan(&f)
            .iter()
            .filter(|a| matches!(a, Action::Register(_)))
            .count(),
        5
    );
}

#[test]
fn pending_migration_or_disabled_services_skip_registration() {
    let mut f = service_fixture();
    f.units.migration_pending = true;
    assert!(
        !plan(&f)
            .iter()
            .any(|a| matches!(a, Action::Register(_) | Action::Stop(_)))
    );
    f.units.migration_pending = false;
    f.settings.services = false;
    assert!(!plan(&f).iter().any(|a| matches!(a, Action::Register(_))));
}

#[test]
fn service_restarts_only_on_revision_change() {
    let mut f = fixture();
    let path = PathBuf::from("coordinator/watchers/service/linux/context.service");
    let rendered = f.layout.claude().join(&path);
    f.inventory
        .sources
        .push((Destination::Claude, path.with_extension("service.template")));
    f.settings.services = true;
    f.settings.needs_write = false;
    f.units.services.insert("context.service".into(), true);
    f.entries
        .insert(rendered.clone(), Entry::File("unit".into()));
    f.entries.insert(
        f.layout
            .claude()
            .join("coordinator/watchers/.registered-revision"),
        Entry::File("abc 123\n".into()),
    );
    assert!(plan(&f).contains(&Action::Restart(rendered.clone())));
    f.units.revision = "abc 123".into();
    assert!(!plan(&f).contains(&Action::Restart(rendered.clone())));
    f.units
        .templates
        .insert(rendered.clone(), "unit @ORCH_CONFIG@".into());
    assert!(plan(&f).contains(&Action::Write(rendered.clone())));
    f.entries.insert(
        rendered.clone(),
        Entry::File(format!("unit {}", f.settings.path.display())),
    );
    assert!(!plan(&f).contains(&Action::Write(rendered.clone())));
    f.units.services.insert("context.service".into(), false);
    assert!(plan(&f).contains(&Action::Register(rendered)));
}

#[test]
fn only_rendered_service_gets_a_backup() {
    let mut f = fixture();
    f.layout.system = System::Mac;
    f.settings.services = true;
    f.units.service_dir = f.layout.home.join("Library/LaunchAgents");
    let path = PathBuf::from("coordinator/watchers/service/macos/context.plist");
    let rendered = f.layout.claude().join(&path);
    let installed = f.units.service_dir.join("context.plist");
    let marker = f
        .layout
        .claude()
        .join("coordinator/watchers/.registered-revision");
    f.inventory
        .sources
        .push((Destination::Claude, path.with_extension("plist.template")));
    f.units.templates.insert(rendered.clone(), "current".into());
    for path in [&rendered, &installed, &marker] {
        f.entries.insert(path.clone(), Entry::File("old".into()));
    }
    let actions = plan(&f);
    assert_protected(&actions, &rendered);
    for path in [installed, marker] {
        assert!(actions.contains(&Action::Write(path.clone())));
        assert!(!actions.contains(&Action::Backup(path)));
    }
}

#[test]
fn herdr_and_chrome_follow_machine_facts() {
    let mut f = fixture();
    f.integration.herdr = Herdr::Foreign;
    assert!(refused(&f));
    f.integration.herdr = Herdr::Install;
    f.integration.chrome = Some("/chrome".into());
    assert!(plan(&f).contains(&Action::Write(f.layout.home.join(".local/bin/herdr"))));
    assert!(plan(&f).contains(&Action::Write(
        "/chrome/NativeMessagingHosts/orch.pr_tabs.json".into()
    )));
    f.integration.font = Some("/font".into());
    f.entries.insert("/font".into(), link("/foreign"));
    assert!(refused(&f));
}

#[test]
fn migration_validates_all_names_before_applying_settings() {
    let old = Path::new("orchestration.env");
    let mut settings = Settings::default();
    for name in [
        "owner",
        "/repo",
        "owner/",
        "owner/a/b",
        "../repo",
        "owner/.",
        "owner/..",
    ] {
        let text = format!("ORCH_PR_AUTHOR=me\nORCH_BIG_REPO_REMOTES='good/repo {name}'");
        assert!(settings.migrate(Path::new("/home/me"), old, &text).is_err());
        assert!(!settings.families.author);
        assert!(settings.migration.is_none());
    }
}

#[test]
fn migration_keeps_repo_order_and_last_setting() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(
            &f.layout.home,
            &old,
            "# repos\nexport ORCH_BIG_REPO_REMOTES='a/b c/d'\nORCH_ENV=herdr\nORCH_ENV=none",
        )
        .unwrap();
    assert!(!f.settings.herdr);
    let mut actions = vec![];
    f.settings.plan(&f, &mut actions);
    let dir = f.layout.claude().join("orchestration-repo-snippets");
    assert_eq!(
        actions[1..3],
        [
            Action::Write(dir.join("a/b.toml")),
            Action::Write(dir.join("c/d.toml"))
        ]
    );
}

#[test]
fn upstream_skill_deletion_removes_all_three_links() {
    let mut f = fixture();
    f.checkout = Checkout::Behind;
    let paths = [
        f.layout.claude(),
        f.layout.plugin(),
        f.layout.home.join(".agents"),
    ]
    .map(|p| p.join("skills/gone"));
    f.manifest = Some(paths.clone().into());
    for path in &paths {
        f.entries.insert(path.clone(), link("/kit/skills/gone"));
    }
    let actions = plan(&f);
    for path in paths {
        assert!(actions.contains(&Action::Remove(path)));
    }
}

fn assert_protected(actions: &[Action], path: &Path) {
    assert!(
        actions
            .windows(2)
            .any(|pair| pair == [Action::Backup(path.into()), Action::Write(path.into())])
    );
}

#[test]
fn edited_chrome_files_are_backed_up_before_writing() {
    let mut f = fixture();
    f.integration.chrome = Some("/chrome".into());
    let launcher = f.layout.claude().join("chrome-pr-tabs/pr-tabs-host");
    let manifest = PathBuf::from("/chrome/NativeMessagingHosts/orch.pr_tabs.json");
    f.entries
        .insert(launcher.clone(), Entry::File("echo mine".into()));
    f.entries
        .insert(manifest.clone(), Entry::File(r#"{"path":"/mine"}"#.into()));
    let actions = plan(&f);
    assert_protected(&actions, &launcher);
    assert_protected(&actions, &manifest);
}

#[test]
fn linked_skills_keeps_personal_backups() {
    let mut f = fixture();
    let skills = f.layout.claude().join("skills");
    let backup = skills.join("old.bak.20250101010101");
    f.entries.insert(skills, link("/dot/skills"));
    f.entries.insert(backup.clone(), Entry::Directory);
    assert!(!plan(&f).contains(&Action::Backup(backup)));
}

#[test]
fn migration_expands_home_and_respects_quoted_comments() {
    let mut f = fixture();
    let old = f.layout.claude().join("orchestration.env");
    for prefix in ["$HOME", "${HOME}"] {
        let text = format!(
            r#"ORCH_REPO_PATH="{prefix}/code/kit"
ORCH_ENV="none" # no herdr
ORCH_PR_AUTHOR="me" # my login
ORCH_WATCHERS_SERVICE="1" # on"#
        );
        f.settings.migrate(&f.layout.home, &old, &text).unwrap();
        assert_eq!(f.settings.repo.as_deref(), Some("/home/me/code/kit"));
        assert!(!f.settings.herdr);
        assert!(f.settings.services && f.settings.families.author);
    }
    assert!(
        f.settings
            .migrate(&f.layout.home, &old, "ORCH_REPO_PATH=$(pwd)")
            .is_err()
    );
    f.settings
        .migrate(&f.layout.home, &old, "ORCH_REPO_PATH='/a # b' # comment")
        .unwrap();
    assert_eq!(f.settings.repo.as_deref(), Some("/a # b"));
}

#[test]
fn disabled_popup_unlinks_once() {
    let mut f = fixture();
    f.settings = Settings::parse(f.settings.path, "[herdr]\ntodo_popup=false").unwrap();
    let id = "combinaut.todo".to_owned();
    let path = f.layout.repo.join("env/herdr/todo-plugin");
    assert!(!plan(&f).contains(&Action::Plugin(path.clone())));
    assert!(!plan(&f).contains(&Action::UnlinkPlugin(id.clone())));
    f.integration
        .plugins
        .insert(id.clone(), format!("local:{}", path.display()));
    assert!(plan(&f).contains(&Action::UnlinkPlugin(id)));
    assert!(!plan(&f).contains(&Action::Plugin(path)));
}

#[test]
fn dangling_foreign_link_survives() {
    let mut f = fixture();
    let path = f.layout.claude().join("obsolete");
    f.manifest = Some([path.clone()].into());
    f.entries.insert(
        path.clone(),
        Entry::Link {
            target: "/foreign".into(),
            resolved: None,
            content: None,
        },
    );
    assert!(!plan(&f).contains(&Action::Remove(path)));
}

#[test]
fn existing_unlisted_source_survives() {
    let mut f = fixture();
    let path = f.layout.claude().join("obsolete");
    f.manifest = Some([path.clone()].into());
    f.entries.insert(path.clone(), link("/kit/existing"));
    assert!(!plan(&f).contains(&Action::Remove(path)));
}

#[test]
fn user_linked_parent_survives() {
    let mut f = fixture();
    f.inventory
        .sources
        .push((Destination::Claude, "hooks/test".into()));
    let parent = f.layout.claude().join("hooks");
    f.entries.insert(parent.clone(), link("/dot/hooks"));
    assert!(!plan(&f).contains(&Action::Backup(parent)));
}

#[test]
fn skill_backups_require_timestamps() {
    let mut f = fixture();
    let skills = f.layout.claude().join("skills");
    let personal = skills.join("mine.bak.keep");
    let backup = skills.join("mine.bak.20250101010101.1");
    f.entries.insert(personal.clone(), Entry::Directory);
    f.entries.insert(backup.clone(), Entry::Directory);
    let actions = plan(&f);
    assert!(actions.contains(&Action::Backup(backup)));
    assert!(!actions.contains(&Action::Backup(personal)));
}

#[test]
fn invalid_json_is_untouched() {
    let mut f = fixture();
    let path = f.layout.claude().join("settings.json");
    f.entries
        .insert(path.clone(), Entry::File("{broken".into()));
    let actions = plan(&f);
    assert!(!actions.contains(&Action::Backup(path)));
    assert!(!actions.iter().any(|a| matches!(a, Action::Merge(..))));
}

#[test]
fn personal_instructions_are_backed_up() {
    let mut f = fixture();
    let paths = [
        f.layout.claude().join("CLAUDE.md"),
        f.layout.codex.join("AGENTS.md"),
    ];
    for path in &paths {
        f.entries.insert(path.clone(), Entry::File("mine".into()));
    }
    let actions = plan(&f);
    for path in &paths {
        assert_protected(&actions, path);
    }
}

#[test]
fn unwrapped_architect_instructions_survive() {
    let mut f = fixture();
    let path = f.layout.claude().join("CLAUDE.md");
    f.entries.insert(
        path.clone(),
        Entry::File("## Agent orchestration: architect, never worker".into()),
    );
    assert!(!plan(&f).contains(&Action::Write(path)));
}

#[test]
fn embedded_marker_blocks_codex_write() {
    let mut f = fixture();
    f.instructions.rules.insert(
        f.layout.claude().join("rules/mine.md"),
        "<!-- orchestration-rules:end -->\n".into(),
    );
    assert!(!plan(&f).contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn agy_cleanup_keeps_personal_rules() {
    let mut f = fixture();
    let dir = f.layout.plugin().join("rules");
    let mine = dir.join("mine.md");
    let old = dir.join("claude-old.md");
    f.entries.insert(mine.clone(), Entry::File("mine".into()));
    f.entries.insert(old.clone(), Entry::File("old".into()));
    let actions = plan(&f);
    assert!(actions.contains(&Action::Remove(old)));
    assert!(!actions.contains(&Action::Remove(mine)));
}

#[test]
fn shared_skills_alias_keeps_one_manifest_entry_per_link() {
    let mut f = fixture();
    f.inventory.skills.push("demo".into());
    f.shared_skills_alias = true;
    let alias = f.layout.home.join(".agents/skills/demo");
    f.manifest = Some(
        targets(&f.layout, &f.inventory)
            .into_keys()
            .filter(|p| p != &alias)
            .collect(),
    );
    let actions = plan(&f);
    assert!(!actions.contains(&Action::Link(alias, "/kit/skills/demo".into())));
    assert!(!actions.contains(&Action::Write(f.layout.claude().join(".orch-links"))));
}

#[test]
fn dangling_claude_creates_target_and_codex_copy() {
    let mut f = fixture();
    let target = PathBuf::from("/dot/CLAUDE.md");
    f.entries.insert(
        f.layout.claude().join("CLAUDE.md"),
        Entry::Link {
            target: target.clone(),
            resolved: None,
            content: None,
        },
    );
    let actions = plan(&f);
    assert!(actions.contains(&Action::Write(target)));
    assert!(actions.contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn reformatted_agy_hook_is_replaced() {
    let mut f = fixture();
    let path = f.layout.plugin().join("hooks.json");
    let text=include_str!("agy-hooks.json").replace("@COMMAND@", "ORCH_CONFIG=/home/me/.claude/orchestration.toml python3 -I -S ~/.claude/hooks/guard-bash-agy.py");
    f.entries.insert(path.clone(), Entry::File(text.clone()));
    assert!(!plan(&f).contains(&Action::Write(path.clone())));
    let compact = serde_json::from_str::<serde_json::Value>(&text)
        .unwrap()
        .to_string();
    f.entries.insert(path.clone(), Entry::File(compact));
    assert_protected(&plan(&f), &path);
}

#[test]
fn known_global_sections_only() {
    let parse = |text| Settings::parse("config".into(), text);
    assert!(parse(include_str!("../../../config/orchestration.toml.example")).is_ok());
    assert!(parse("[mystery]\nx=1").is_err());
}

#[test]
fn installer_rewrites_without_backing_up_selected_targets() {
    let mut f = fixture();
    f.integration.herdr = Herdr::Install;
    f.integration.font = Some("/font".into());
    let old = f.layout.claude().join("orchestration.env");
    f.settings
        .migrate(&f.layout.home, &old, "ORCH_BIG_REPO_REMOTES=acme/web")
        .unwrap();
    let paths = [
        f.layout.claude().join(".orch-links"),
        f.settings.path.clone(),
        f.layout
            .claude()
            .join("orchestration-repo-snippets/acme/web.toml"),
        f.layout.home.join(".local/bin/herdr"),
        "/font".into(),
    ];
    for path in &paths {
        f.entries
            .insert(path.clone(), Entry::File("personal".into()));
    }
    let actions = plan(&f);
    for path in &paths {
        assert!(actions.contains(&Action::Write(path.clone())));
        assert!(!actions.contains(&Action::Backup(path.clone())));
    }
}

#[test]
fn sidebar_and_radar_require_their_machine_facts() {
    let mut f = fixture();
    let agents = f.layout.repo.join("env/herdr/agents-plugin");
    assert!(!plan(&f).contains(&Action::Plugin(agents.clone())));
    f.integration.sidebar = Sidebar::Ready;
    assert!(plan(&f).contains(&Action::Plugin(agents.clone())));
    assert!(!plan(&f).contains(&Action::RetireRadar));
    f.integration.plugins.insert(
        "combinaut.agents".into(),
        format!("local:{}", agents.display()),
    );
    f.integration.sidebar = Sidebar::ManagedRadar;
    assert!(!plan(&f).contains(&Action::Plugin(agents)));
    assert!(plan(&f).contains(&Action::RetireRadar));
}

#[test]
fn linked_instructions_back_up_the_files_the_installer_edits() {
    let mut f = fixture();
    let targets = [
        PathBuf::from("/dot/CLAUDE.md"),
        PathBuf::from("/dot/AGENTS.md"),
    ];
    for (path, target) in [
        f.layout.claude().join("CLAUDE.md"),
        f.layout.codex.join("AGENTS.md"),
    ]
    .into_iter()
    .zip(&targets)
    {
        f.entries.insert(
            path,
            Entry::Link {
                target: target.clone(),
                resolved: Some(target.clone()),
                content: Some("personal text".into()),
            },
        );
    }
    let actions = plan(&f);
    for target in &targets {
        assert_protected(&actions, target);
    }
}
