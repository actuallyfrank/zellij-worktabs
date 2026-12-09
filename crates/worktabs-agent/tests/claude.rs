use std::path::PathBuf;

use worktabs_agent::{AgentError, AgentHook, Claude, HookEvent};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/claude")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn parse(name: &str) -> HookEvent {
    Claude.parse(&fixture(name)).expect("valid payload")
}

fn paths(p: &[&str]) -> Vec<PathBuf> {
    p.iter().map(PathBuf::from).collect()
}

#[test]
fn enter_worktree_dedupes_cwd_and_worktree_path() {
    let e = parse("enter_worktree.json");
    assert_eq!(e.tool, "EnterWorktree");
    assert_eq!(
        e.cwd,
        Some(PathBuf::from("/w/repo-a/.claude/worktrees/feat-x"))
    );
    assert_eq!(e.paths, paths(&["/w/repo-a/.claude/worktrees/feat-x"]));
}

#[test]
fn exit_worktree_with_a_string_response() {
    let e = parse("exit_worktree.json");
    assert_eq!(e.tool, "ExitWorktree");
    assert_eq!(e.paths, paths(&["/w/repo-a"]));
    assert!(e.may_remove_worktrees());
}

#[test]
fn bash() {
    let e = parse("bash.json");
    assert_eq!(e.tool, "Bash");
    assert_eq!(e.paths, paths(&["/w/repo-a/.claude/worktrees/feat-x/src"]));
    assert!(e.may_remove_worktrees());
}

#[test]
fn edit_takes_the_file_path() {
    let e = parse("edit.json");
    assert_eq!(e.tool, "Edit");
    assert_eq!(
        e.paths,
        paths(&["/w", "/w/repo-b/.claude/worktrees/feat-x/README.md"])
    );
    assert!(!e.may_remove_worktrees());
}

#[test]
fn write_takes_the_file_path() {
    let e = parse("write.json");
    assert_eq!(e.tool, "Write");
    assert_eq!(
        e.paths,
        paths(&[
            "/w/repo-a/.claude/worktrees/feat-x",
            "/w/repo-a/.claude/worktrees/feat-x/new.txt"
        ])
    );
}

#[test]
fn not_json_is_a_typed_error() {
    assert!(matches!(
        Claude.parse(&fixture("not_json.txt")),
        Err(AgentError::InvalidJson(_))
    ));
    assert!(matches!(Claude.parse("[1]"), Err(AgentError::NotAnObject)));
}

#[test]
fn missing_fields_give_an_empty_event() {
    let e = Claude.parse("{}").expect("object");
    assert_eq!(e, HookEvent::default());
}
