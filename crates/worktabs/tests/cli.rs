//! The `worktabs` command line, against temporary repos. No Zellij needed.

mod common;

use assert_cmd::assert::OutputAssertExt;
use common::Sandbox;

const SUBCOMMANDS: [&str; 6] = ["hook", "tab", "sync", "done", "prune", "doctor"];

// --- Single binary with subcommands

#[test]
fn help_lists_every_subcommand() {
    let sb = Sandbox::new();
    let out = sb
        .worktabs(&["--help"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8_lossy(&out);
    for sub in SUBCOMMANDS {
        assert!(
            out.contains(&format!("  {sub} ")),
            "{sub} missing from:\n{out}"
        );
    }
}

#[test]
fn no_subcommand_prints_usage_to_stderr() {
    let r = Sandbox::new().run(&[]);
    assert_ne!(r.code, Some(0));
    assert!(r.stdout.is_empty());
    assert!(
        r.stderr.contains("Usage: worktabs <COMMAND>"),
        "{}",
        r.stderr
    );
}

#[test]
fn version() {
    let r = Sandbox::new().run(&["--version"]);
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.stdout.trim(),
        format!("worktabs {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn every_subcommand_has_help() {
    let sb = Sandbox::new();
    for sub in SUBCOMMANDS {
        let r = sb.run(&[sub, "--help"]);
        assert_eq!(r.code, Some(0), "{sub}");
        assert!(
            r.stdout.contains(&format!("Usage: worktabs {sub}")),
            "{sub}: {}",
            r.stdout
        );
    }
}

// --- Flags in any position

fn feature(sb: &Sandbox) -> std::path::PathBuf {
    let repo = sb.repo("repo-a");
    sb.worktree(&repo, "feat-x")
}

#[test]
fn flag_after_the_name() {
    for args in [["done", "feat-x", "--yes"], ["done", "--yes", "feat-x"]] {
        let sb = Sandbox::new();
        let wt = feature(&sb);
        let r = sb.run(&args);
        assert_eq!(r.code, Some(0), "{args:?}: {}", r.stderr);
        assert!(r.stdout.contains("- repo-a:feat-x"), "{}", r.stdout);
        assert!(!wt.exists(), "{args:?}");
    }
}

#[test]
fn unknown_flag_changes_nothing() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    let r = sb.run(&["done", "--force", "feat-x"]);
    assert_eq!(r.code, Some(2));
    assert!(
        r.stderr.contains("--force") && r.stderr.contains("Usage: worktabs done"),
        "{}",
        r.stderr
    );
    assert!(wt.exists());
    let r = sb.run(&["prune", "feat-x"]);
    assert_eq!(r.code, Some(2));
}

#[test]
fn subcommand_help_removes_nothing() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    let r = sb.run(&["done", "--help", "feat-x"]);
    assert_eq!(r.code, Some(0));
    assert!(r.stdout.contains("Usage: worktabs done"));
    assert!(wt.exists());
}

// --- Configuration

#[test]
fn unknown_config_key_fails_prune() {
    let sb = Sandbox::new();
    let file = sb.write_config("worktre_dir = \"x\"\n");
    let r = sb.run(&["prune"]);
    assert_ne!(r.code, Some(0));
    assert!(
        r.stderr.contains(&file.display().to_string()),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("worktre_dir"), "{}", r.stderr);
}

#[test]
fn absolute_worktree_dir_fails() {
    let sb = Sandbox::new();
    sb.write_config("worktree_dir = \"/abs\"\n");
    let r = sb.run(&["prune", "--dry-run"]);
    assert_ne!(r.code, Some(0));
    assert!(
        r.stderr.contains("worktree_dir must be a relative path"),
        "{}",
        r.stderr
    );
}

#[test]
fn explicit_config_path_and_configured_folder() {
    let sb = Sandbox::new();
    let repo = sb.repo("repo-a");
    common::git(
        &repo,
        &["worktree", "add", "-q", ".wt/login", "-b", "login"],
    );
    let file = sb.root.join("elsewhere.toml");
    std::fs::write(&file, "worktree_dir = \".wt\"\n").expect("write");
    sb.write_config("worktre_dir = \"broken, but ignored\"\n");
    let r = common::output(
        sb.worktabs(&["prune", "--dry-run", "--no-fetch"])
            .env("WORKTABS_CONFIG", &file),
    );
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.split_whitespace().collect::<Vec<_>>()
                == ["repo-a", "login", "empty", "remove"]),
        "{}",
        r.stdout
    );
}

#[test]
fn legacy_workspace_variable() {
    let sb = Sandbox::new();
    feature(&sb);
    let elsewhere = sb.root.join("home");
    let r = common::output(
        sb.worktabs(&["prune", "--dry-run", "--no-fetch"])
            .current_dir(&elsewhere)
            .env("CW_WORKSPACE", &sb.ws),
    );
    assert!(
        r.stdout
            .starts_with(&format!("Workspace: {}\n", sb.ws.display())),
        "{}",
        r.stdout
    );
}

// --- Confirmation and output

#[test]
fn run_by_an_agent_without_yes() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    for args in [&["done", "feat-x"][..], &["prune", "--no-fetch"][..]] {
        let r = sb.run(args);
        assert_eq!(r.code, Some(0), "{args:?}");
        assert!(
            r.stderr.contains("No terminal to ask"),
            "{args:?}: {}",
            r.stderr
        );
        assert!(
            r.stdout.ends_with("Nothing removed.\n"),
            "{args:?}: {}",
            r.stdout
        );
        assert!(wt.exists());
    }
}

#[test]
fn done_dry_run() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    let r = sb.run(&["done", "--dry-run", "feat-x"]);
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert!(
        r.stdout.starts_with("Worktrees called 'feat-x':\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("remove worktree and branch (empty)"),
        "{}",
        r.stdout
    );
    assert!(!r.stderr.contains("No terminal"));
    assert!(wt.exists());
}

#[test]
fn done_unknown_feature() {
    let sb = Sandbox::new();
    feature(&sb);
    let r = sb.run(&["done", "nope"]);
    assert_eq!(r.code, Some(1));
    assert!(
        r.stderr
            .contains(&format!("no worktree called 'nope' in {}", sb.ws.display())),
        "{}",
        r.stderr
    );
}

#[test]
fn done_missing_name_outside_zellij() {
    let r = Sandbox::new().run(&["done"]);
    assert_ne!(r.code, Some(0));
    assert!(r.stderr.contains("usage: worktabs done"), "{}", r.stderr);
}

#[test]
fn done_refuses_with_uncommitted_work() {
    let sb = Sandbox::new();
    let a = sb.repo("repo-a");
    let b = sb.repo("repo-b");
    let wa = sb.worktree(&a, "feat-x");
    let wb = sb.worktree(&b, "feat-x");
    std::fs::write(wb.join("wip.txt"), "wip").expect("write");
    let r = sb.run(&["done", "--yes", "feat-x"]);
    assert_eq!(r.code, Some(1));
    assert!(
        r.stdout
            .contains("repo-b: uncommitted changes\n    ?? wip.txt"),
        "{}",
        r.stdout
    );
    assert!(
        r.stderr.contains("stopped, nothing removed"),
        "{}",
        r.stderr
    );
    assert!(wa.exists() && wb.exists());
}

#[test]
fn done_keeps_unmerged_branch_and_deletes_empty_one() {
    let sb = Sandbox::new();
    let a = sb.repo("repo-a");
    let b = sb.repo("repo-b");
    let wa = sb.worktree(&a, "feat-x");
    sb.worktree(&b, "feat-x");
    common::git(&wa, &["commit", "-q", "--allow-empty", "-m", "work"]);
    std::fs::write(wa.join("f.txt"), "f").expect("write");
    common::git(&wa, &["add", "."]);
    common::git(&wa, &["commit", "-q", "-m", "file"]);
    let r = sb.run(&["done", "--yes", "feat-x"]);
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert!(r
        .stdout
        .contains("If Claude in this tab was working in these worktrees, start a new session."));
    let has = |repo: &std::path::Path| {
        common::git_env(std::process::Command::new("git").arg("-C").arg(repo).args([
            "rev-parse",
            "--verify",
            "-q",
            "feat-x",
        ]))
        .status()
        .expect("git")
        .success()
    };
    assert!(has(&a), "repo-a branch kept");
    assert!(!has(&b), "repo-b branch deleted");
}

#[test]
fn prune_nothing_found() {
    let sb = Sandbox::new();
    sb.repo("repo-a");
    let r = sb.run(&["prune", "--no-fetch"]);
    assert_eq!(r.code, Some(0));
    assert_eq!(
        r.stdout,
        format!("Workspace: {}\nNo worktrees found.\n", sb.ws.display())
    );
}

#[test]
fn sync_outside_zellij() {
    let r = Sandbox::new().run(&["sync", "x"]);
    assert_ne!(r.code, Some(0));
    assert!(
        r.stderr.contains("run this inside a Zellij pane"),
        "{}",
        r.stderr
    );
}

// --- Hook never blocks Claude

fn hook(sb: &Sandbox, payload: &str, zellij_env: bool) -> (common::Run, String) {
    use std::io::Write;
    let log = sb.root.join("zellij-calls.log");
    let bin = sb.fake_bin(
        "zellij",
        &format!("echo \"$@\" >> '{}'\nexit 1", log.display()),
    );
    let mut cmd = sb.worktabs(&["hook", "claude"]);
    cmd.env("PATH", sb.path_with(&bin));
    if zellij_env {
        cmd.env("ZELLIJ_SESSION_NAME", "worktabs-test-none")
            .env("ZELLIJ_PANE_ID", "1");
    }
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(payload.as_bytes())
        .expect("write");
    let run = common::Run::from(child.wait_with_output().expect("wait"));
    (run, std::fs::read_to_string(&log).unwrap_or_default())
}

#[test]
fn hook_outside_zellij() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    let (r, calls) = hook(
        &sb,
        &format!("{{\"tool_name\":\"Edit\",\"cwd\":\"{}\"}}", wt.display()),
        false,
    );
    assert_eq!(r.code, Some(0));
    assert_eq!(calls, "");
}

#[test]
fn hook_invalid_payload() {
    let sb = Sandbox::new();
    let (r, calls) = hook(&sb, "not json", true);
    assert_eq!(r.code, Some(0));
    assert!(r.stderr.contains("not valid JSON"), "{}", r.stderr);
    assert_eq!(calls, "");
}

#[test]
fn hook_invalid_config() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    sb.write_config("this is not toml");
    let (r, calls) = hook(
        &sb,
        &format!("{{\"tool_name\":\"Edit\",\"cwd\":\"{}\"}}", wt.display()),
        true,
    );
    assert_eq!(r.code, Some(0));
    assert!(r.stderr.contains("config.toml"), "{}", r.stderr);
    assert_eq!(calls, "");
}

#[test]
fn hook_edit_outside_a_worktree_makes_no_zellij_call() {
    let sb = Sandbox::new();
    let repo = sb.repo("repo-a");
    let (r, calls) = hook(
        &sb,
        &format!("{{\"tool_name\":\"Edit\",\"cwd\":\"{}\"}}", repo.display()),
        true,
    );
    assert_eq!(
        (r.code, r.stderr.as_str(), calls.as_str()),
        (Some(0), "", "")
    );
}

#[test]
fn hook_zellij_failure_goes_to_stderr() {
    let sb = Sandbox::new();
    let wt = feature(&sb);
    let (r, calls) = hook(
        &sb,
        &format!("{{\"tool_name\":\"Edit\",\"cwd\":\"{}\"}}", wt.display()),
        true,
    );
    assert_eq!(r.code, Some(0));
    assert!(
        r.stderr
            .starts_with("worktabs: `zellij action list-panes` failed"),
        "{}",
        r.stderr
    );
    assert!(calls.contains("list-panes -a -j"), "{calls}");
}

// --- Doctor

#[test]
fn doctor_old_zellij() {
    let sb = Sandbox::new();
    let bin = sb.fake_bin("zellij", "echo 'zellij 0.45.0'");
    let r = common::output(sb.worktabs(&["doctor"]).env("PATH", sb.path_with(&bin)));
    assert_ne!(r.code, Some(0));
    let line = r
        .stdout
        .lines()
        .find(|l| l.contains("zellij 0.45"))
        .unwrap_or_default();
    assert!(
        line.starts_with("FAIL") && line.contains("0.46 or later is required"),
        "{}",
        r.stdout
    );
}

#[test]
fn doctor_broken_config() {
    let sb = Sandbox::new();
    let file = sb.write_config("worktree_dir = ");
    let r = sb.run(&["doctor"]);
    assert_ne!(r.code, Some(0));
    let line = r
        .stdout
        .lines()
        .find(|l| l.contains("config"))
        .unwrap_or_default();
    assert!(
        line.starts_with("FAIL") && line.contains(&file.display().to_string()),
        "{}",
        r.stdout
    );
}

#[test]
fn doctor_warns_about_legacy_names() {
    let sb = Sandbox::new();
    let r = common::output(sb.worktabs(&["doctor"]).env("CW_WORKSPACE", "/x"));
    assert!(
        r.stdout
            .lines()
            .any(|l| l == "warn  CW_WORKSPACE is deprecated in favour of WORKTABS_WORKSPACE"),
        "{}",
        r.stdout
    );
}

// --- Legacy names and the hook launcher

fn repo_file(p: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(p)
}

#[test]
fn old_name_still_works() {
    let sb = Sandbox::new();
    feature(&sb);
    let bin_dir = std::path::Path::new(env!("CARGO_BIN_EXE_worktabs"))
        .parent()
        .expect("dir")
        .to_path_buf();
    let new = sb.run(&["prune", "--dry-run", "--no-fetch"]);
    let base = sb.worktabs(&[]);
    let mut shim = std::process::Command::new(repo_file("bin/cw-prune"));
    shim.args(["--dry-run", "--no-fetch"])
        .current_dir(&sb.ws)
        .env_clear();
    for (k, v) in base.get_envs() {
        if let Some(v) = v {
            shim.env(k, v);
        }
    }
    shim.env("PATH", sb.path_with(&bin_dir));
    let old = common::output(&mut shim);
    assert_eq!(
        (old.code, &old.stdout, &old.stderr),
        (new.code, &new.stdout, &new.stderr)
    );
    assert!(new.stdout.contains("feat-x"));
}

#[test]
fn launcher_exits_0_without_a_binary() {
    let sb = Sandbox::new();
    let out = std::process::Command::new("sh")
        .arg(repo_file("hooks/worktabs-hook.sh"))
        .env("PATH", "/usr/bin:/bin")
        .env("CLAUDE_PLUGIN_ROOT", &sb.root)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}
