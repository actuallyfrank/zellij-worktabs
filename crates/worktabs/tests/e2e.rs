//! End-to-end test against a throwaway Zellij session and a throwaway workspace (the port of the
//! prototype's `test/run.sh`). Touches none of your own sessions or repos.
//!
//! Needs `zellij` (0.46+) and `script`; run with `cargo test -p worktabs -- --ignored`.
//! `e2e_binary` calls `worktabs` directly; `e2e_shims` goes through `bin/cw-*` and
//! `hooks/worktabs-hook.sh`.

mod common;

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{git, Sandbox};
use serde_json::Value;

/// Polls `cond` until it holds or `timeout` passes.
fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if cond() {
            return true;
        }
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

const WAIT: Duration = Duration::from_secs(5);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

/// A background Zellij session with a 220x60 client attached; killed on drop.
struct Session {
    name: String,
    client: Child,
}

impl Session {
    fn start(name: &str, cwd: &Path) -> Self {
        let status = Command::new("zellij")
            .args(["attach", "-b", name])
            .current_dir(cwd)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("zellij runs");
        assert!(status.success(), "cannot start a background session");
        // A background session only gets a real size once a client is attached.
        let inner = format!("stty cols 220 rows 60; exec zellij attach {name}");
        let script = if cfg!(target_os = "macos") {
            format!("sleep 600 | script -q /dev/null bash -c '{inner}'")
        } else {
            format!("sleep 600 | script -q -c \"bash -c '{inner}'\" /dev/null")
        };
        let client = Command::new("sh")
            .args(["-c", &script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .expect("client starts");
        let s = Self {
            name: name.to_owned(),
            client,
        };
        assert!(
            wait_until(Duration::from_secs(10), || s.tabs().is_some_and(|t| t
                .iter()
                .any(|t| t["display_area_columns"] == 220))),
            "session did not come up with an attached 220-column client"
        );
        s
    }

    fn action(&self, args: &[&str]) -> Option<String> {
        let out = Command::new("zellij")
            .args(["--session", &self.name, "action"])
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn json(&self, args: &[&str]) -> Option<Vec<Value>> {
        serde_json::from_str(&self.action(args)?).ok()
    }

    fn panes(&self) -> Vec<Value> {
        self.json(&["list-panes", "-a", "-j"]).unwrap_or_default()
    }

    fn tabs(&self) -> Option<Vec<Value>> {
        self.json(&["list-tabs", "-j"])
    }

    fn pane_id(&self, title: &str) -> Option<u64> {
        self.panes()
            .iter()
            .find(|p| p["is_plugin"] == false && p["title"] == title)
            .and_then(|p| p["id"].as_u64())
    }

    fn tab_of_pane(&self, pane: u64) -> Option<u64> {
        self.panes()
            .iter()
            .find(|p| p["is_plugin"] == false && p["id"] == pane)
            .and_then(|p| p["tab_id"].as_u64())
    }

    fn count_tabs(&self, name: &str) -> usize {
        self.tabs()
            .unwrap_or_default()
            .iter()
            .filter(|t| t["name"] == name)
            .count()
    }

    fn tab_id(&self, name: &str) -> Option<u64> {
        self.tabs()?
            .iter()
            .find(|t| t["name"] == name)
            .and_then(|t| t["tab_id"].as_u64())
    }

    fn tab_name(&self, id: u64) -> Option<String> {
        self.tabs()?
            .iter()
            .find(|t| t["tab_id"] == id)
            .and_then(|t| t["name"].as_str().map(str::to_owned))
    }

    fn active_tab(&self) -> Option<u64> {
        self.tabs()?
            .iter()
            .find(|t| t["active"] == true)
            .and_then(|t| t["tab_id"].as_u64())
    }

    /// The sorted, comma-joined titles of a tab's terminal panes.
    fn tab_panes(&self, tab: u64) -> String {
        let mut t: Vec<String> = self
            .panes()
            .iter()
            .filter(|p| p["is_plugin"] == false && p["tab_id"] == tab)
            .filter_map(|p| p["title"].as_str().map(str::to_owned))
            .collect();
        t.sort();
        t.join(",")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let quiet = |args: &[&str]| {
            let _ = Command::new("zellij")
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        };
        quiet(&["kill-session", &self.name]);
        quiet(&["delete-session", &self.name]);
        // The client runs in its own process group: end all of it.
        let pid = self.client.id() as i32;
        #[allow(unsafe_code)]
        // SAFETY: kill only sends a signal to the group the test created.
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        let _ = self.client.wait();
    }
}

/// Collects check results, like `test/run.sh`: every check runs, failures are listed at the end.
#[derive(Default)]
struct Checks {
    failed: Vec<String>,
}

impl Checks {
    fn section(&self, name: &str) {
        eprintln!("{name}");
    }

    fn check(&mut self, name: &str, ok: bool) {
        eprintln!("  {}   {name}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            self.failed.push(name.to_owned());
        }
    }

    fn finish(self) {
        assert!(
            self.failed.is_empty(),
            "{} failed: {:?}",
            self.failed.len(),
            self.failed
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Via {
    Binary,
    Shims,
}

struct E2e {
    sb: Sandbox,
    via: Via,
    session: String,
    bin_dir: PathBuf,
    config: PathBuf,
    layout: PathBuf,
}

impl E2e {
    /// `worktabs <sub>`, or its `cw-<sub>` shim, run in `dir` with the test's environment.
    fn cmd(&self, sub: &str, args: &[&str], dir: &Path, pane: Option<u64>) -> Command {
        let mut cmd = match (self.via, sub) {
            (Via::Shims, "hook") => Command::new(repo_root().join("hooks/worktabs-hook.sh")),
            (Via::Shims, _) => Command::new(repo_root().join(format!("bin/cw-{sub}"))),
            (Via::Binary, _) => {
                let mut c = Command::new(env!("CARGO_BIN_EXE_worktabs"));
                c.arg(sub);
                c
            }
        };
        if self.via == Via::Binary && sub == "hook" {
            cmd.arg("claude");
        }
        // The real HOME, so zellij finds its sessions; nothing else of the developer's setup.
        for v in common::SCRUB {
            cmd.env_remove(v);
        }
        common::git_env(&mut cmd);
        let path = format!(
            "{}:{}",
            self.bin_dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        cmd.args(args)
            .current_dir(dir)
            .env("PATH", path)
            .env("WORKTABS_CONFIG", &self.config)
            .env("WORKTABS_WORKSPACE", &self.sb.ws)
            .env("WORKTABS_WORKTREE_LAYOUT", &self.layout)
            .env("ZELLIJ_SESSION_NAME", &self.session);
        if let Some(p) = pane {
            cmd.env("ZELLIJ_PANE_ID", p.to_string());
        }
        cmd
    }

    fn hook(&self, payload: &str, pane: u64) -> Option<i32> {
        let mut child = self
            .cmd("hook", &[], &self.sb.ws, Some(pane))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("hook runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(payload.as_bytes())
            .expect("payload");
        child.wait().expect("hook ends").code()
    }

    fn run(&self, sub: &str, args: &[&str], pane: Option<u64>) -> common::Run {
        common::output(&mut self.cmd(sub, args, &self.sb.ws, pane))
    }
}

fn commit(dir: &Path, msg: &str) {
    git(dir, &["commit", "-q", "--allow-empty", "-m", msg]);
}

fn run_e2e(via: Via) {
    let sb = Sandbox::new();
    let tmp = sb.root.clone();
    let ws = sb.ws.clone();
    let session = format!(
        "worktabs-e2e-{}-{}",
        std::process::id(),
        if via == Via::Shims { "s" } else { "b" }
    );
    let bin_dir = Path::new(env!("CARGO_BIN_EXE_worktabs"))
        .parent()
        .expect("bin dir")
        .to_path_buf();
    let mut c = Checks::default();

    eprintln!("workspace: {}", ws.display());
    for r in ["repo-a", "repo-b"] {
        let repo = sb.repo(r);
        sb.worktree(&repo, "feat-x");
    }
    let wt_a = ws.join("repo-a/.claude/worktrees/feat-x");
    let wt_b = ws.join("repo-b/.claude/worktrees/feat-x");
    commit(&wt_a, "work");

    // The real layouts, except that "nvim" records the directory it starts in, and nothing
    // needs nvim, lazygit or claude installed.
    let cwds = tmp.join("cwds.txt");
    let root = repo_root();
    let worktree_kdl = std::fs::read_to_string(root.join("layouts/worktree.kdl")).expect("layout");
    let layout = tmp.join("worktree.kdl");
    std::fs::write(
        &layout,
        worktree_kdl
            .replace(
                r#"command="nvim" size="55%" focus=true"#,
                &format!(r#"command="bash" size="55%" focus=true {{ args "-c" "pwd >> {}; exec sleep 600"; }}"#, cwds.display()),
            )
            .replace(r#"command="lazygit""#, r#"command="sleep" { args "600"; }"#),
    )
    .expect("write layout");
    let agent_kdl = std::fs::read_to_string(root.join("layouts/agent.kdl")).expect("layout");
    std::fs::write(
        tmp.join("agent.kdl"),
        agent_kdl.replace(r#"command="claude""#, r#"command="bash""#),
    )
    .expect("write");

    let z = Session::start(&session, &ws);
    let e = E2e {
        sb,
        via,
        session,
        bin_dir,
        config: tmp.join("no-config.toml"),
        layout: layout.clone(),
    };

    let opened = z.action(&[
        "new-tab",
        "--layout",
        &tmp.join("agent.kdl").display().to_string(),
        "--cwd",
        &ws.display().to_string(),
    ]);
    let up = wait_until(WAIT, || {
        z.pane_id("claude").is_some() && z.pane_id("shell").is_some()
    });
    if !up {
        eprintln!(
            "new-tab: {opened:?}\npanes: {:#?}",
            z.panes()
                .iter()
                .map(|p| (&p["id"], &p["is_plugin"], &p["tab_id"], &p["title"]))
                .collect::<Vec<_>>()
        );
    }
    let claude = z.pane_id("claude");
    let shell = z.pane_id("shell");
    let agent_tab = claude.and_then(|p| z.tab_of_pane(p));
    z.action(&["go-to-tab-by-id", "0"]); // the user is looking at another tab
    wait_until(WAIT, || z.active_tab() == Some(0));

    c.section("layout");
    c.check(
        "claude and shell panes exist",
        claude.is_some() && shell.is_some() && agent_tab.is_some(),
    );
    c.check(
        "the worktree layout parses",
        std::fs::read_to_string(&layout).is_ok_and(|l| l.contains("exec sleep 600")),
    );
    let (Some(claude), Some(shell), Some(agent_tab)) = (claude, shell, agent_tab) else {
        return c.finish();
    };

    c.section("hook: Claude enters repo-a's worktree");
    let a = wt_a.display();
    e.hook(&format!(r#"{{"tool_name":"EnterWorktree","cwd":"{a}","tool_response":{{"worktreePath":"{a}"}}}}"#), claude);
    c.check(
        "a tab named repo-a:feat-x opens",
        wait_until(WAIT, || z.count_tabs("repo-a:feat-x") == 1),
    );
    let tab_a = z.tab_id("repo-a:feat-x").unwrap_or(u64::MAX);
    c.check(
        "it holds nvim and lazygit",
        wait_until(WAIT, || z.tab_panes(tab_a) == "lazygit,nvim"),
    );
    let started_in = |p: &Path| {
        std::fs::read_to_string(&cwds).is_ok_and(|s| s.lines().any(|l| Path::new(l) == p))
    };
    c.check(
        "they start in the worktree",
        wait_until(WAIT, || started_in(&wt_a)),
    );
    c.check(
        "Claude's tab is renamed to feat-x",
        wait_until(WAIT, || z.tab_name(agent_tab).as_deref() == Some("feat-x")),
    );
    c.check("the user stays on their own tab", z.active_tab() == Some(0));

    c.section("hook: same worktree again");
    e.hook(
        &format!(r#"{{"tool_name":"Bash","cwd":"{a}/src"}}"#),
        claude,
    );
    std::thread::sleep(Duration::from_millis(500));
    c.check("no second tab", z.count_tabs("repo-a:feat-x") == 1);

    c.section("hook: Edit in repo-b's worktree from the workspace root");
    let (w, b) = (ws.display(), wt_b.display());
    e.hook(
        &format!(
            r#"{{"tool_name":"Edit","cwd":"{w}","tool_input":{{"file_path":"{b}/README.md"}}}}"#
        ),
        claude,
    );
    c.check(
        "a tab named repo-b:feat-x opens",
        wait_until(WAIT, || z.count_tabs("repo-b:feat-x") == 1),
    );
    c.check(
        "Claude's tab name is unchanged",
        z.tab_name(agent_tab).as_deref() == Some("feat-x"),
    );
    c.check(
        "the user still stays on their own tab",
        z.active_tab() == Some(0),
    );

    c.section("hook: concurrent runs for a new worktree");
    let wt_c = e.sb.worktree(&ws.join("repo-b"), "race");
    let race = format!(
        r#"{{"tool_name":"EnterWorktree","cwd":"{}"}}"#,
        wt_c.display()
    );
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| e.hook(&race, claude));
        }
    });
    wait_until(WAIT, || z.count_tabs("repo-b:race") > 0);
    std::thread::sleep(Duration::from_millis(500));
    c.check("exactly one tab opens", z.count_tabs("repo-b:race") == 1);
    if let Some(id) = z.tab_id("repo-b:race") {
        z.action(&["close-tab-by-id", &id.to_string()]);
    }
    git(
        &ws.join("repo-b"),
        &["worktree", "remove", &wt_c.display().to_string()],
    );
    git(&ws.join("repo-b"), &["branch", "-q", "-D", "race"]);

    c.section("workspace detection (without WORKTABS_WORKSPACE)");
    let ws_of = |dir: &Path| {
        let mut cmd = e.cmd("prune", &["--dry-run", "--no-fetch"], dir, None);
        cmd.env_remove("WORKTABS_WORKSPACE");
        let out = common::output(&mut cmd).stdout;
        out.lines()
            .next()
            .and_then(|l| l.strip_prefix("Workspace: "))
            .map(PathBuf::from)
    };
    c.check(
        "from the workspace folder: itself",
        ws_of(&ws).as_deref() == Some(ws.as_path()),
    );
    c.check(
        "from a repo: the folder holding it",
        ws_of(&ws.join("repo-a")).as_deref() == Some(ws.as_path()),
    );
    c.check(
        "from a worktree: the folder holding its main repo",
        ws_of(&wt_a).as_deref() == Some(ws.as_path()),
    );
    std::fs::create_dir_all(wt_a.join("sub")).expect("mkdir");
    c.check(
        "from a subfolder of a worktree: the same",
        ws_of(&wt_a.join("sub")).as_deref() == Some(ws.as_path()),
    );
    std::fs::remove_dir(wt_a.join("sub")).expect("rmdir");

    c.section("hook: no-ops");
    let before = z.tabs().map(|t| t.len());
    let rc1 = e.hook(
        &format!(r#"{{"tool_name":"Bash","cwd":"{w}/repo-a"}}"#),
        claude,
    );
    let mut outside = e.cmd("hook", &[], &ws, None);
    outside
        .env_remove("ZELLIJ_SESSION_NAME")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = outside.spawn().expect("hook");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(format!(r#"{{"cwd":"{a}"}}"#).as_bytes())
        .expect("write");
    let rc2 = child.wait().expect("wait").code();
    let rc3 = e.hook("not json", claude);
    std::thread::sleep(Duration::from_millis(500));
    c.check(
        "main checkout, outside Zellij and bad input change nothing",
        z.tabs().map(|t| t.len()) == before,
    );
    c.check("hook always exits 0", [rc1, rc2, rc3] == [Some(0); 3]);

    c.section("sync");
    if let Some(id) = z.tab_id("repo-b:feat-x") {
        z.action(&["close-tab-by-id", &id.to_string()]);
    }
    wait_until(WAIT, || z.count_tabs("repo-b:feat-x") == 0);
    let out = e.run("sync", &[], Some(shell));
    c.check(
        "prints each worktree",
        out.stdout == "+ repo-a:feat-x\n+ repo-b:feat-x\n",
    );
    c.check(
        "reopens the closed tab",
        wait_until(WAIT, || z.count_tabs("repo-b:feat-x") == 1),
    );
    c.check(
        "leaves the open one single",
        z.count_tabs("repo-a:feat-x") == 1,
    );
    let lazygit = z.pane_id("lazygit");
    let out = lazygit.map(|p| e.run("sync", &[], Some(p)));
    c.check(
        "takes the feature name from a worktree tab too",
        out.is_some_and(|o| o.code == Some(0) && o.stdout.contains("+ repo-a:feat-x")),
    );

    c.section("hook: worktree removed");
    let repo_a = ws.join("repo-a");
    let doomed = e.sb.worktree(&repo_a, "doomed");
    e.hook(
        &format!(
            r#"{{"tool_name":"EnterWorktree","cwd":"{}"}}"#,
            doomed.display()
        ),
        claude,
    );
    z.action(&["new-tab", "--no-focus", "--name", "notes:todo"]);
    wait_until(WAIT, || {
        z.count_tabs("repo-a:doomed") == 1 && z.count_tabs("notes:todo") == 1
    });
    let doomed_tab = z.tab_id("repo-a:doomed");
    let doomed_pane = z
        .panes()
        .iter()
        .find(|p| p["is_plugin"] == false && p["tab_id"].as_u64() == doomed_tab)
        .and_then(|p| p["id"].as_u64())
        .unwrap_or(u64::MAX);
    git(
        &repo_a,
        &["worktree", "remove", &doomed.display().to_string()],
    );

    e.hook(
        &format!(r#"{{"tool_name":"Bash","cwd":"{w}"}}"#),
        doomed_pane,
    );
    std::thread::sleep(Duration::from_millis(500));
    c.check(
        "never closes the tab Claude is in",
        z.count_tabs("repo-a:doomed") == 1,
    );

    e.hook(
        &format!(r#"{{"tool_name":"ExitWorktree","cwd":"{w}/repo-a"}}"#),
        claude,
    );
    c.check(
        "closes the tab after ExitWorktree",
        wait_until(WAIT, || z.count_tabs("repo-a:doomed") == 0),
    );
    c.check(
        "keeps tabs of existing worktrees",
        z.count_tabs("repo-a:feat-x") == 1 && z.count_tabs("repo-b:feat-x") == 1,
    );
    c.check(
        "keeps tabs that are not about a workspace repo",
        z.count_tabs("notes:todo") == 1,
    );
    c.check(
        "keeps Claude's tab",
        z.tab_name(agent_tab).as_deref() == Some("feat-x"),
    );

    git(
        &repo_a,
        &[
            "worktree",
            "add",
            "-q",
            &doomed.display().to_string(),
            "doomed",
        ],
    );
    e.hook(
        &format!(
            r#"{{"tool_name":"EnterWorktree","cwd":"{}"}}"#,
            doomed.display()
        ),
        claude,
    );
    wait_until(WAIT, || z.count_tabs("repo-a:doomed") == 1);
    git(
        &repo_a,
        &["worktree", "remove", &doomed.display().to_string()],
    );
    e.hook(&format!(r#"{{"tool_name":"Bash","cwd":"{w}"}}"#), claude);
    c.check(
        "closes the tab after a Bash removal",
        wait_until(WAIT, || z.count_tabs("repo-a:doomed") == 0),
    );
    git(&repo_a, &["branch", "-q", "-D", "doomed"]);
    if let Some(id) = z.tab_id("notes:todo") {
        z.action(&["close-tab-by-id", &id.to_string()]);
    }

    c.section("done");
    std::fs::write(wt_a.join("wip.txt"), "").expect("write");
    let out = e.run("done", &["--yes"], Some(shell));
    c.check(
        "refuses with uncommitted work",
        out.code != Some(0) && wt_a.is_dir() && wt_b.is_dir() && z.count_tabs("repo-a:feat-x") == 1,
    );
    std::fs::remove_file(wt_a.join("wip.txt")).expect("rm");
    let out = e.run("done", &["--yes"], Some(shell));
    c.check(
        "removes both worktrees",
        out.code == Some(0) && !wt_a.exists() && !wt_b.exists(),
    );
    c.check(
        "closes their tabs",
        wait_until(WAIT, || {
            z.count_tabs("repo-a:feat-x") == 0 && z.count_tabs("repo-b:feat-x") == 0
        }),
    );
    c.check("keeps Claude's tab", z.tab_name(agent_tab).is_some());
    let has_branch = |repo: &Path, b: &str| {
        common::git_env(Command::new("git").arg("-C").arg(repo).args([
            "rev-parse",
            "--verify",
            "-q",
            b,
        ]))
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    };
    c.check(
        "keeps repo-a branch (unmerged commit)",
        has_branch(&repo_a, "feat-x"),
    );
    c.check(
        "deletes repo-b branch (empty)",
        !has_branch(&ws.join("repo-b"), "feat-x"),
    );

    c.section("prune");
    let wts = repo_a.join(".claude/worktrees");
    let origin = tmp.join("origin-a.git");
    git(
        &tmp,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            &origin.display().to_string(),
        ],
    );
    git(
        &repo_a,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    git(&repo_a, &["push", "-q", "-u", "origin", "main"]);
    // merged: pushed, then merged into origin/main
    let merged = e.sb.worktree(&repo_a, "merged");
    commit(&merged, "m");
    git(&merged, &["push", "-q", "-u", "origin", "merged"]);
    git(&repo_a, &["merge", "-q", "--ff-only", "merged"]);
    git(&repo_a, &["push", "-q", "origin", "main"]);
    // gone: pushed, then the remote branch was deleted (a completed, squashed PR)
    let gone = e.sb.worktree(&repo_a, "gone");
    commit(&gone, "g");
    git(&gone, &["push", "-q", "-u", "origin", "gone"]);
    git(&repo_a, &["push", "-q", "origin", "--delete", "gone"]);
    // empty: never got a commit
    e.sb.worktree(&repo_a, "empty");
    // open: unmerged work that was never pushed
    let open = e.sb.worktree(&repo_a, "open");
    std::fs::write(open.join("o.txt"), "o").expect("write");
    git(&open, &["add", "."]);
    commit(&open, "o");
    // dirty: uncommitted work
    let dirty = e.sb.worktree(&repo_a, "dirty");
    std::fs::write(dirty.join("wip.txt"), "").expect("write");

    let out = e.run("prune", &["--dry-run"], None).stdout;
    let row = |name: &str, state: &str, mark: &str| {
        out.lines()
            .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["repo-a", name, state, mark])
    };
    c.check("merged -> remove", row("merged", "merged", "remove"));
    c.check(
        "gone -> remove (after fetch --prune)",
        row("gone", "gone", "remove"),
    );
    c.check("empty -> remove", row("empty", "empty", "remove"));
    c.check("open -> keep", row("open", "open", "keep"));
    c.check("dirty -> keep", row("dirty", "dirty", "keep"));
    c.check(
        "dry run removes nothing",
        wts.join("merged").is_dir() && wts.join("gone").is_dir(),
    );
    e.run("prune", &["--yes"], None);
    c.check(
        "removes merged, gone and empty",
        !wts.join("merged").exists() && !wts.join("gone").exists() && !wts.join("empty").exists(),
    );
    c.check(
        "keeps open and dirty",
        wts.join("open").is_dir() && wts.join("dirty").is_dir(),
    );
    c.check(
        "deletes branches of removed worktrees",
        ["merged", "gone", "empty"]
            .iter()
            .all(|b| !has_branch(&repo_a, b)),
    );
    c.check(
        "keeps branches of kept worktrees",
        has_branch(&repo_a, "open") && has_branch(&repo_a, "dirty"),
    );

    drop(z);
    c.finish();
}

#[test]
#[ignore = "needs zellij; run with --ignored"]
fn e2e_binary() {
    run_e2e(Via::Binary);
}

#[test]
#[ignore = "needs zellij and the shims in bin/; run with --ignored"]
fn e2e_shims() {
    run_e2e(Via::Shims);
}
