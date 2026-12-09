use std::path::PathBuf;

use worktabs_core::ports::{Snapshot, TabInfo};
use worktabs_zellij::{parse_panes, parse_version};

fn fixture(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/zellij-0.46.1")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[test]
fn default_session() {
    let panes = parse_panes(&fixture("list-panes-default.json")).expect("parses");
    let snap = Snapshot::new(panes);
    assert_eq!(
        snap.tabs(),
        vec![TabInfo {
            id: 0,
            name: "Tab #1".into()
        }]
    );
    // Plugin and terminal panes share ids; only the terminal pane counts.
    assert_eq!(
        snap.tab_of_pane(0),
        Some(TabInfo {
            id: 0,
            name: "Tab #1".into()
        })
    );
    assert_eq!(snap.tab_of_pane(2), None);
}

#[test]
fn session_with_a_worktree_tab() {
    let snap =
        Snapshot::new(parse_panes(&fixture("list-panes-worktree-tab.json")).expect("parses"));
    assert_eq!(
        snap.tabs(),
        vec![
            TabInfo {
                id: 0,
                name: "Tab #1".into()
            },
            TabInfo {
                id: 1,
                name: "repo-a:feat-x".into()
            }
        ]
    );
    assert_eq!(snap.tab_ids_named("repo-a:feat-x"), vec![1]);
    let titles: Vec<_> = snap
        .panes
        .iter()
        .filter(|p| !p.is_plugin && p.tab_id == 1)
        .map(|p| p.title.as_str())
        .collect();
    assert_eq!(titles, vec!["nvim", "lazygit"]);
}

#[test]
fn new_tab_prints_the_id() {
    assert_eq!(
        fixture("new-tab-stdout.txt").trim().parse::<u32>().ok(),
        Some(1)
    );
}

#[test]
fn missing_required_field_is_named() {
    let json = fixture("list-panes-default.json").replace("\"tab_id\"", "\"tab_idx\"");
    let err = parse_panes(&json).expect_err("missing field").to_string();
    assert!(err.contains("missing field `tab_id`"), "{err}");
}

#[test]
fn unknown_fields_are_ignored() {
    let json = r#"[{"id":1,"is_plugin":false,"tab_id":2,"tab_position":0,"tab_name":"t","title":"x","new_field":[1]}]"#;
    assert_eq!(parse_panes(json).expect("parses").len(), 1);
}

#[test]
fn versions() {
    assert_eq!(parse_version("zellij 0.46.1"), Some((0, 46, 1)));
    assert_eq!(parse_version("zellij 0.45.0\n"), Some((0, 45, 0)));
    assert_eq!(
        parse_version("git version 2.54.0 (Apple Git-157)"),
        Some((2, 54, 0))
    );
    assert_eq!(parse_version("nothing"), None);
}
