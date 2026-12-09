use super::*;
use crate::fakes::{FakeFs, FakeMux, FakeVcs};
use crate::ports::UpstreamInfo;

const WA: &str = "/w/repo-a/.claude/worktrees/feat-x";
const WB: &str = "/w/repo-b/.claude/worktrees/feat-x";

struct World {
    config: Config,
    fs: FakeFs,
    vcs: FakeVcs,
}

impl World {
    fn new() -> Self {
        let fs = FakeFs::new()
            .repo("/w/repo-a")
            .repo("/w/repo-b")
            .dir(WA)
            .dir(WB)
            .dir("/w/notes");
        let vcs = FakeVcs::new()
            .repo("/w/repo-a", &[WA])
            .repo("/w/repo-b", &[WB]);
        Self {
            config: Config::default(),
            fs,
            vcs,
        }
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            config: &self.config,
            fs: &self.fs,
            vcs: &self.vcs,
        }
    }
}

fn event(tool: &str, cwd: &str, extra: &[&str]) -> HookEvent {
    let mut paths = vec![PathBuf::from(cwd)];
    paths.extend(extra.iter().map(PathBuf::from));
    HookEvent {
        tool: tool.into(),
        cwd: Some(cwd.into()),
        paths,
    }
}

fn open(name: &str, cwd: &str) -> Action {
    Action::OpenTab {
        name: name.into(),
        cwd: cwd.into(),
        layout: Layout::Builtin,
    }
}

fn actions(plan: &Plan) -> Vec<Action> {
    plan.actions().cloned().collect()
}

// Claude is pane 1 in tab 1 ("Tab #2"); the user's tab 0 holds pane 0.
fn mux(extra: &[(u32, u32, &str)]) -> FakeMux {
    let mut panes = vec![(0, 0, "Tab #1"), (1, 1, "Tab #2")];
    panes.extend_from_slice(extra);
    FakeMux::new(&panes)
}

fn hook(w: &World, m: &FakeMux, e: &HookEvent) -> Vec<Action> {
    actions(&plan_hook(w.ctx(), m, e, 1).expect("plan"))
}

#[test]
fn claude_enters_a_worktree_handled_once() {
    let w = World::new();
    let a = hook(&w, &mux(&[]), &event("EnterWorktree", WA, &[WA]));
    assert_eq!(
        a,
        vec![
            open("repo-a:feat-x", WA),
            Action::RenameTab {
                id: 1,
                name: "feat-x".into()
            }
        ]
    );
}

#[test]
fn edit_in_another_repos_worktree() {
    let w = World::new();
    let a = hook(
        &w,
        &FakeMux::new(&[(0, 0, "Tab #1"), (1, 1, "feat-x")]),
        &event("Edit", "/w", &[&format!("{WB}/README.md")]),
    );
    assert_eq!(a, vec![open("repo-b:feat-x", WB)]);
}

#[test]
fn already_named_claude_tab_is_not_renamed() {
    let w = World::new();
    let m = FakeMux::new(&[(1, 1, "feat-x")]);
    assert_eq!(
        hook(&w, &m, &event("Edit", WB, &[])),
        vec![open("repo-b:feat-x", WB)]
    );
}

#[test]
fn worktree_already_has_a_tab() {
    let w = World::new();
    let m = mux(&[(5, 2, "repo-a:feat-x")]);
    assert_eq!(
        hook(&w, &m, &event("Bash", &format!("{WA}/src"), &[])),
        vec![Action::RenameTab {
            id: 1,
            name: "feat-x".into()
        }]
    );
}

#[test]
fn closed_tab_comes_back() {
    let w = World::new();
    let m = FakeMux::new(&[(1, 1, "feat-x"), (5, 2, "repo-b:feat-x")]);
    assert_eq!(
        hook(&w, &m, &event("Edit", WA, &[])),
        vec![open("repo-a:feat-x", WA)]
    );
}

#[test]
fn configured_layout_is_used() {
    let mut w = World::new();
    w.config.worktree_layout = Layout::File("/l/wt.kdl".into());
    let a = hook(&w, &FakeMux::new(&[(1, 1, "x")]), &event("Edit", WA, &[]));
    assert_eq!(
        a,
        vec![Action::OpenTab {
            name: "repo-a:feat-x".into(),
            cwd: WA.into(),
            layout: Layout::File("/l/wt.kdl".into())
        }]
    );
}

#[test]
fn missing_worktree_folder_opens_nothing() {
    let w = World::new();
    let m = mux(&[]);
    assert!(hook(
        &w,
        &m,
        &event("Edit", "/w/repo-a/.claude/worktrees/nope", &[])
    )
    .is_empty());
    assert_eq!(m.calls.get(), 0);
}

#[test]
fn edit_outside_a_worktree_makes_no_zellij_call() {
    let w = World::new();
    for tool in ["Edit", "Write", "EnterWorktree"] {
        let m = mux(&[]);
        assert!(hook(&w, &m, &event(tool, "/w/repo-a", &["/w/repo-a/src/x.rs"])).is_empty());
        assert_eq!(m.calls.get(), 0, "{tool}");
    }
}

#[test]
fn commands_that_touch_neither_path() {
    let w = World::new();
    let m = mux(&[]);
    assert!(hook(&w, &m, &event("Bash", "/w/repo-a", &[])).is_empty());
}

#[test]
fn main_checkout_opens_no_tab() {
    let w = World::new();
    let a = hook(&w, &mux(&[]), &event("Bash", "/w/repo-a", &[]));
    assert!(!a.iter().any(|a| matches!(a, Action::OpenTab { .. })));
}

#[test]
fn one_snapshot_per_run() {
    let w = World::new();
    let m = mux(&[]);
    hook(&w, &m, &event("Bash", WA, &[WB]));
    assert_eq!(m.calls.get(), 1);
}

fn orphan_world() -> (World, FakeMux) {
    let mut w = World::new();
    w.fs = w.fs.repo("/w/a:b").dir("/w/a:b/.claude/worktrees/x");
    let m = FakeMux::new(&[
        (1, 1, "feat-x"),
        (2, 2, "repo-a:feat-x"),
        (3, 3, "repo-a:doomed"),
        (4, 4, "notes:todo"),
        (5, 5, "repo-b:made-up"),
        (6, 6, "a:b:x"),
        (7, 7, "ghost:y"),
    ]);
    (w, m)
}

#[test]
fn orphans_close_after_exit_worktree_and_bash() {
    let (w, m) = orphan_world();
    for tool in ["ExitWorktree", "Bash"] {
        let a = hook(&w, &m, &event(tool, "/w/repo-a", &[]));
        // doomed (removed) and the user-named tab matching a repo; not notes:todo, a:b:x,
        // ghost:y or the existing repo-a:feat-x.
        assert_eq!(
            a,
            vec![Action::CloseTab { id: 3 }, Action::CloseTab { id: 5 }],
            "{tool}"
        );
    }
}

#[test]
fn edit_never_closes_orphans() {
    let (w, m) = orphan_world();
    assert!(hook(&w, &m, &event("Edit", WA, &[]))
        .iter()
        .all(|a| !matches!(a, Action::CloseTab { .. })));
}

#[test]
fn claude_inside_the_orphan_tab() {
    let (w, m) = orphan_world();
    let p = plan_hook(w.ctx(), &m, &event("Bash", "/w", &[]), 3).expect("plan");
    assert_eq!(actions(&p), vec![Action::CloseTab { id: 5 }]);
}

#[test]
fn unknown_own_pane_closes_nothing() {
    let (w, m) = orphan_world();
    assert!(
        actions(&plan_hook(w.ctx(), &m, &event("Bash", "/w", &[]), 99).expect("plan")).is_empty()
    );
}

#[test]
fn configured_worktree_folder() {
    let mut w = World::new();
    w.config.worktree_dir = ".wt".into();
    w.fs = w.fs.dir("/w/repo-a/.wt/login");
    let a = hook(
        &w,
        &FakeMux::new(&[(1, 1, "x")]),
        &event("Edit", "/w/repo-a/.wt/login/f", &[]),
    );
    assert_eq!(a, vec![open("repo-a:login", "/w/repo-a/.wt/login")]);
}

#[test]
fn zellij_failure_is_an_error() {
    let w = World::new();
    let m = FakeMux {
        fail: true,
        ..mux(&[])
    };
    assert!(plan_hook(w.ctx(), &m, &event("Edit", WA, &[]), 1).is_err());
}

#[test]
fn plan_without_opens() {
    let w = World::new();
    let p = plan_hook(w.ctx(), &mux(&[]), &event("Edit", WA, &[]), 1).expect("plan");
    assert!(p.opens_tabs());
    let p = p.without_opens();
    assert!(!p.opens_tabs());
    assert_eq!(
        actions(&p),
        vec![Action::RenameTab {
            id: 1,
            name: "feat-x".into()
        }]
    );
}

// --- sync

fn sync(w: &World, m: &FakeMux, pane: u32, name: Option<&str>) -> Result<Plan, SyncError> {
    plan_sync(
        w.ctx(),
        &m.snapshot().expect("snap"),
        pane,
        name,
        Path::new("/w"),
    )
}

#[test]
fn sync_reopens_a_closed_tab() {
    let w = World::new();
    let m = FakeMux::new(&[(1, 1, "feat-x"), (2, 2, "repo-a:feat-x")]);
    let p = sync(&w, &m, 1, None).expect("plan");
    assert_eq!(actions(&p), vec![open("repo-b:feat-x", WB)]);
    let ok: Vec<_> = p.steps.iter().filter_map(|s| s.ok.clone()).collect();
    assert_eq!(ok, vec!["+ repo-a:feat-x", "+ repo-b:feat-x"]);
}

#[test]
fn sync_from_a_worktree_tab() {
    let w = World::new();
    let m = FakeMux::new(&[(1, 1, "feat-x"), (2, 2, "repo-a:feat-x")]);
    let p = sync(&w, &m, 2, None).expect("plan");
    assert_eq!(actions(&p), vec![open("repo-b:feat-x", WB)]);
}

#[test]
fn sync_renames_a_default_named_tab() {
    let w = World::new();
    let p = sync(&w, &mux(&[]), 1, Some("feat-x")).expect("plan");
    assert!(actions(&p).contains(&Action::RenameTab {
        id: 1,
        name: "feat-x".into()
    }));
}

#[test]
fn sync_without_feature_name() {
    let w = World::new();
    assert_eq!(sync(&w, &mux(&[]), 1, None), Err(SyncError::NoFeatureName));
}

#[test]
fn sync_unknown_feature() {
    let w = World::new();
    let err = sync(&w, &mux(&[]), 1, Some("nope")).expect_err("unknown");
    assert_eq!(err.to_string(), "no worktree called 'nope' in /w");
}

// --- done and prune

fn up(gone: bool, oid: Option<&str>) -> UpstreamInfo {
    UpstreamInfo {
        upstream: Some("refs/remotes/origin/x".into()),
        gone,
        oid: oid.map(str::to_owned),
    }
}

#[test]
fn done_with_uncommitted_work_anywhere() {
    let mut w = World::new();
    w.vcs.dirty.insert(WB.into(), vec!["?? wip.txt".into()]);
    let err = select_done(w.ctx(), Path::new("/w"), "feat-x").expect_err("dirty");
    assert_eq!(
        err,
        DoneError::Dirty(vec![("repo-b".into(), vec!["?? wip.txt".into()])])
    );
}

#[test]
fn done_unknown_feature() {
    let w = World::new();
    let err = select_done(w.ctx(), Path::new("/w"), "nope").expect_err("none");
    assert_eq!(err.to_string(), "no worktree called 'nope' in /w");
}

#[test]
fn done_clean_feature_across_two_repos() {
    let mut w = World::new();
    w.vcs.branches.insert(WA.into(), "feat-x".into());
    w.vcs.branches.insert(WB.into(), "feat-x".into());
    w.vcs.refs.insert(("/w/repo-a".into(), "main".into()));
    w.vcs.refs.insert(("/w/repo-b".into(), "main".into()));
    // repo-b's branch has nothing beyond main: empty. repo-a's has a commit: open.
    w.vcs.ancestry.insert((
        "/w/repo-b".into(),
        "refs/heads/feat-x".into(),
        "main".into(),
    ));
    let wts = select_done(w.ctx(), Path::new("/w"), "feat-x").expect("clean");
    let m = FakeMux::new(&[
        (1, 1, "feat-x"),
        (2, 2, "repo-a:feat-x"),
        (3, 3, "repo-b:feat-x"),
    ]);
    let p = plan_done(
        w.ctx(),
        "feat-x",
        &wts,
        &Recorded::new(),
        Some(&m.snapshot().expect("snap")),
    )
    .expect("plan");
    assert_eq!(
        actions(&p),
        vec![
            Action::CloseTab { id: 2 },
            Action::RemoveWorktree {
                repo: "/w/repo-a".into(),
                path: WA.into()
            },
            Action::PruneWorktrees {
                repo: "/w/repo-a".into()
            },
            Action::CloseTab { id: 3 },
            Action::RemoveWorktree {
                repo: "/w/repo-b".into(),
                path: WB.into()
            },
            Action::DeleteBranch {
                repo: "/w/repo-b".into(),
                branch: "feat-x".into()
            },
            Action::PruneWorktrees {
                repo: "/w/repo-b".into()
            },
        ]
    );
    assert_eq!(p.report[0], "Worktrees called 'feat-x':");
    assert!(
        p.report[1]
            .trim_end()
            .ends_with("remove worktree, keep branch (not merged)"),
        "{}",
        p.report[1]
    );
    assert!(
        p.report[2].ends_with("remove worktree and branch (empty)"),
        "{}",
        p.report[2]
    );
    assert_eq!(
        p.steps
            .iter()
            .filter_map(|s| s.ok.as_deref())
            .collect::<Vec<_>>(),
        vec!["- repo-a:feat-x", "- repo-b:feat-x"]
    );
}

#[test]
fn done_outside_zellij_closes_no_tab() {
    let w = World::new();
    let wts = select_done(w.ctx(), Path::new("/w"), "feat-x").expect("clean");
    let p = plan_done(w.ctx(), "feat-x", &wts, &Recorded::new(), None).expect("plan");
    assert!(!actions(&p)
        .iter()
        .any(|a| matches!(a, Action::CloseTab { .. })));
}

fn prune_world() -> World {
    let r = "/w/repo-a";
    let wt = |n: &str| format!("{r}/.claude/worktrees/{n}");
    let names = ["merged", "gone", "empty", "open", "dirty"];
    let mut fs = FakeFs::new()
        .repo(r)
        .repo("/w/repo-b")
        .dir(&format!("{r}/.claude/worktrees/stray"));
    for n in names {
        fs = fs.dir(&wt(n));
    }
    let paths: Vec<String> = names.iter().map(|n| wt(n)).collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut vcs = FakeVcs::new().repo(r, &refs).repo("/w/repo-b", &[]);
    for n in names {
        vcs.branches.insert(wt(n).into(), n.into());
    }
    vcs.origin_head.insert(r.into(), "origin/main".into());
    let tip = |n: &str| format!("refs/heads/{n}");
    vcs.ancestry
        .insert((r.into(), tip("merged"), "origin/main".into()));
    vcs.ancestry
        .insert((r.into(), tip("empty"), "origin/main".into()));
    vcs.ancestry.insert((r.into(), tip("gone"), "g1".into()));
    vcs.dirty
        .insert(wt("dirty").into(), vec!["?? wip.txt".into()]);
    vcs.upstreams.insert(
        r.into(),
        [
            ("merged".to_owned(), up(false, Some("m1"))),
            ("gone".to_owned(), up(true, None)),
        ]
        .into(),
    );
    World {
        config: Config::default(),
        fs,
        vcs,
    }
}

#[test]
fn prune_mixed_states() {
    let w = prune_world();
    let recorded: Recorded = [(
        "/w/repo-a".into(),
        [("gone".to_owned(), up(false, Some("g1")))].into(),
    )]
    .into();
    let repos = prune_repos(w.ctx(), Path::new("/w"));
    assert_eq!(repos, vec![PathBuf::from("/w/repo-a")]);
    let p = plan_prune(w.ctx(), &repos, &recorded, None).expect("plan");
    assert_eq!((p.total, p.removable), (5, 3));
    let rows: Vec<Vec<&str>> = p.plan.report[1..6]
        .iter()
        .map(|r| r.split_whitespace().collect())
        .collect();
    assert_eq!(
        rows,
        vec![
            vec!["repo-a", "dirty", "dirty", "keep"],
            vec!["repo-a", "empty", "empty", "remove"],
            vec!["repo-a", "gone", "gone", "remove"],
            vec!["repo-a", "merged", "merged", "remove"],
            vec!["repo-a", "open", "open", "keep"],
        ]
    );
    assert_eq!(
        p.plan.report[7],
        "3 of 5 can go. dirty = uncommitted work, open = branch not merged."
    );
    let deleted: Vec<_> = p
        .plan
        .actions()
        .filter_map(|a| match a {
            Action::DeleteBranch { branch, .. } => Some(branch.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(deleted, vec!["empty", "gone", "merged"]);
    // The table keeps the prototype's columns.
    assert_eq!(
        p.plan.report[3],
        format!("{:<28} {:<56} {:<7} {}", "repo-a", "gone", "gone", "remove")
    );
}

#[test]
fn prune_gone_with_unpushed_commits_is_kept() {
    let w = prune_world();
    // Recorded upstream tip does not contain the local tip: commits were added after the push.
    let recorded: Recorded = [(
        "/w/repo-a".into(),
        [("gone".to_owned(), up(false, Some("old")))].into(),
    )]
    .into();
    let p = plan_prune(w.ctx(), &[PathBuf::from("/w/repo-a")], &recorded, None).expect("plan");
    assert!(p
        .plan
        .report
        .iter()
        .any(|r| r.split_whitespace().collect::<Vec<_>>() == ["repo-a", "gone", "open", "keep"]));
}

#[test]
fn prune_nothing_found() {
    let w = World::new();
    let p = plan_prune(w.ctx(), &[], &Recorded::new(), None).expect("plan");
    assert_eq!(p.total, 0);
    assert!(p.plan.report.is_empty());
}
