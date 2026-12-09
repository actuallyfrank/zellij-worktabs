//! Planners: decide what to change, as a [`Plan`] the binary executes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::branch::{classify, default_branch, gather_facts, BranchState};
use crate::config::{Config, Layout};
use crate::paths::{canonical, worktree_of, WorktreeRef};
use crate::ports::{Fs, Mux, PortError, Snapshot, TabInfo, Upstreams, Vcs};
use crate::tabname::{feature_name, is_default_name, parse_label};
use crate::workspace::{repo_names, resolve_workspace, workspace_repos, worktrees_named};

/// One change to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open a tab without taking focus.
    OpenTab {
        name: String,
        cwd: PathBuf,
        layout: Layout,
    },
    RenameTab {
        id: u32,
        name: String,
    },
    CloseTab {
        id: u32,
    },
    RemoveWorktree {
        repo: PathBuf,
        path: PathBuf,
    },
    DeleteBranch {
        repo: PathBuf,
        branch: String,
    },
    PruneWorktrees {
        repo: PathBuf,
    },
}

/// Actions run in order; the first failure ends the step, and the next step still runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    pub actions: Vec<Action>,
    /// Printed to stdout when every action succeeded.
    pub ok: Option<String>,
    /// Printed to stderr, with the error, when an action failed.
    pub fail: Option<String>,
}

impl Step {
    fn silent(actions: Vec<Action>) -> Self {
        Self {
            actions,
            ..Self::default()
        }
    }
}

/// What a command will do: lines to print first, steps to run, lines to print after.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub report: Vec<String>,
    pub steps: Vec<Step>,
    pub after: Vec<String>,
}

impl Plan {
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.steps.iter().flat_map(|s| s.actions.iter())
    }

    /// Whether running the plan opens a tab (and so needs the tab lock).
    pub fn opens_tabs(&self) -> bool {
        self.actions().any(|a| matches!(a, Action::OpenTab { .. }))
    }

    /// The plan without its `OpenTab` actions.
    pub fn without_opens(mut self) -> Self {
        for s in &mut self.steps {
            s.actions.retain(|a| !matches!(a, Action::OpenTab { .. }));
        }
        self
    }
}

/// What the planners read through.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub config: &'a Config,
    pub fs: &'a dyn Fs,
    pub vcs: &'a dyn Vcs,
}

impl std::fmt::Debug for Ctx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ctx")
            .field("config", self.config)
            .finish_non_exhaustive()
    }
}

impl Ctx<'_> {
    fn wd(&self) -> &Path {
        &self.config.worktree_dir
    }

    fn workspace_of(&self, dir: &Path) -> PathBuf {
        resolve_workspace(self.config.workspace.as_deref(), dir, self.vcs, self.fs)
    }
}

/// A finished tool call of the agent, reduced to what the hook needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookEvent {
    pub tool: String,
    pub cwd: Option<PathBuf>,
    /// Every path in the payload, `cwd` included, each once.
    pub paths: Vec<PathBuf>,
}

impl HookEvent {
    /// Tool calls after which worktrees may have been removed.
    pub fn may_remove_worktrees(&self) -> bool {
        matches!(self.tool.as_str(), "Bash" | "ExitWorktree")
    }
}

/// The distinct worktrees the paths lie in, in order of first appearance.
pub fn detect_worktrees(paths: &[PathBuf], ctx: Ctx<'_>) -> Vec<WorktreeRef> {
    let mut found: Vec<WorktreeRef> = Vec::new();
    for p in paths {
        if let Some(wt) = worktree_of(p, ctx.wd(), ctx.fs) {
            if !found.contains(&wt) {
                found.push(wt);
            }
        }
    }
    found
}

/// Opens the missing tabs of `wts`, and renames `own` after the first one while it has its
/// default name. With `announce`, each worktree's step prints `+ <label>`.
fn ensure_tabs(
    snap: &Snapshot,
    wts: &[WorktreeRef],
    own: Option<&TabInfo>,
    ctx: Ctx<'_>,
    announce: bool,
) -> Vec<Step> {
    let mut steps: Vec<Step> = wts
        .iter()
        .map(|wt| {
            let label = wt.label();
            let mut actions = Vec::new();
            if snap.tab_ids_named(&label).is_empty() {
                actions.push(Action::OpenTab {
                    name: label.clone(),
                    cwd: wt.path(ctx.wd()),
                    layout: ctx.config.worktree_layout.clone(),
                });
            }
            Step {
                actions,
                ok: announce.then(|| format!("+ {label}")),
                fail: Some(format!("{label}: could not open the tab")),
            }
        })
        .collect();
    if let (Some(own), Some(first)) = (own, wts.first()) {
        if is_default_name(&own.name) {
            steps.push(Step::silent(vec![Action::RenameTab {
                id: own.id,
                name: first.name.clone(),
            }]));
        }
    }
    steps
}

/// Closes the `<repo>:<name>` tabs of workspace repos whose worktree folder is missing, except
/// `own`.
fn close_orphans(snap: &Snapshot, own: &TabInfo, workspace: &Path, ctx: Ctx<'_>) -> Vec<Step> {
    let names = repo_names(&workspace_repos(workspace, ctx.fs));
    snap.tabs()
        .into_iter()
        .filter(|t| t.id != own.id)
        .filter(|t| {
            parse_label(&t.name, &names).is_some_and(|p| {
                p.known_repo
                    && !ctx
                        .fs
                        .is_dir(&WorktreeRef::new(workspace.join(p.repo), p.name).path(ctx.wd()))
            })
        })
        .map(|t| Step::silent(vec![Action::CloseTab { id: t.id }]))
        .collect()
}

/// Plans the hook run for one tool call of the agent in pane `own_pane`.
///
/// Takes no snapshot (makes no Zellij call) when there is nothing to do.
pub fn plan_hook(
    ctx: Ctx<'_>,
    mux: &dyn Mux,
    event: &HookEvent,
    own_pane: u32,
) -> Result<Plan, PortError> {
    let wts: Vec<WorktreeRef> = detect_worktrees(&event.paths, ctx)
        .into_iter()
        .filter(|wt| ctx.fs.is_dir(&wt.path(ctx.wd())))
        .collect();
    let orphan_cwd = event
        .cwd
        .as_deref()
        .filter(|_| event.may_remove_worktrees());
    if wts.is_empty() && orphan_cwd.is_none() {
        return Ok(Plan::default());
    }

    let snap = mux.snapshot()?;
    let own = snap.tab_of_pane(own_pane);
    let mut plan = Plan {
        steps: ensure_tabs(&snap, &wts, own.as_ref(), ctx, false),
        ..Plan::default()
    };
    // Without knowing Claude's own tab, closing anything could close it.
    if let (Some(cwd), Some(own)) = (orphan_cwd, own.as_ref()) {
        plan.steps
            .extend(close_orphans(&snap, own, &ctx.workspace_of(cwd), ctx));
    }
    Ok(plan)
}

/// The feature name of the tab pane `pane` is in.
pub fn feature_of_pane(snap: &Snapshot, pane: u32, repos: &[String]) -> Option<String> {
    snap.tab_of_pane(pane)
        .and_then(|t| feature_name(&t.name, repos))
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("no feature name: pass one, or name this tab first")]
    NoFeatureName,
    #[error("no worktree called '{name}' in {}", workspace.display())]
    NoWorktree { name: String, workspace: PathBuf },
}

/// Plans `worktabs sync`: a tab for every worktree called `name` (default: the feature name of
/// `own_pane`'s tab) in the workspace of `cwd`.
pub fn plan_sync(
    ctx: Ctx<'_>,
    snap: &Snapshot,
    own_pane: u32,
    name: Option<&str>,
    cwd: &Path,
) -> Result<Plan, SyncError> {
    let workspace = ctx.workspace_of(cwd);
    let repos = workspace_repos(&workspace, ctx.fs);
    let name = match name {
        Some(n) => n.to_owned(),
        None => {
            feature_of_pane(snap, own_pane, &repo_names(&repos)).ok_or(SyncError::NoFeatureName)?
        }
    };
    let wts = worktrees_named(&repos, ctx.wd(), &name, ctx.fs);
    if wts.is_empty() {
        return Err(SyncError::NoWorktree { name, workspace });
    }
    let own = snap.tab_of_pane(own_pane);
    Ok(Plan {
        steps: ensure_tabs(snap, &wts, own.as_ref(), ctx, true),
        ..Plan::default()
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DoneError {
    #[error("no worktree called '{name}' in {}", workspace.display())]
    NoWorktree { name: String, workspace: PathBuf },
    /// Worktrees with uncommitted work: `(repo name, git status lines)`.
    #[error("stopped, nothing removed. Commit or discard first.")]
    Dirty(Vec<(String, Vec<String>)>),
    #[error(transparent)]
    Port(#[from] PortError),
}

/// Selects the worktrees `worktabs done` acts on, and refuses when any has uncommitted work.
pub fn select_done(
    ctx: Ctx<'_>,
    workspace: &Path,
    name: &str,
) -> Result<Vec<WorktreeRef>, DoneError> {
    let wts = worktrees_named(&workspace_repos(workspace, ctx.fs), ctx.wd(), name, ctx.fs);
    if wts.is_empty() {
        return Err(DoneError::NoWorktree {
            name: name.to_owned(),
            workspace: workspace.to_path_buf(),
        });
    }
    let mut dirty = Vec::new();
    for wt in &wts {
        let files = ctx.vcs.dirty_files(&wt.path(ctx.wd()))?;
        if !files.is_empty() {
            dirty.push((repo_base(&wt.repo), files));
        }
    }
    if dirty.is_empty() {
        Ok(wts)
    } else {
        Err(DoneError::Dirty(dirty))
    }
}

/// Upstream information per repo, recorded before `git fetch --prune`.
pub type Recorded = HashMap<PathBuf, Upstreams>;

/// A worktree with its branch and state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classified {
    pub wt: WorktreeRef,
    pub branch: Option<String>,
    pub state: BranchState,
}

/// Classifies worktrees, reading git through `ctx.vcs`.
pub fn classify_all(
    ctx: Ctx<'_>,
    wts: &[WorktreeRef],
    recorded: &Recorded,
) -> Result<Vec<Classified>, PortError> {
    let mut per_repo: HashMap<PathBuf, (Option<String>, Upstreams)> = HashMap::new();
    let mut out = Vec::with_capacity(wts.len());
    for wt in wts {
        if !per_repo.contains_key(&wt.repo) {
            let facts = (
                default_branch(ctx.vcs, &wt.repo),
                ctx.vcs.upstreams(&wt.repo)?,
            );
            per_repo.insert(wt.repo.clone(), facts);
        }
        let (default, current) = &per_repo[&wt.repo];
        let path = wt.path(ctx.wd());
        let branch = ctx.vcs.branch_of(&path)?;
        let state = if ctx.vcs.dirty_files(&path)?.is_empty() {
            let recorded = recorded.get(&wt.repo).unwrap_or(current);
            classify(&gather_facts(
                ctx.vcs,
                &wt.repo,
                branch.clone(),
                default.as_deref(),
                recorded,
                current,
            )?)
        } else {
            BranchState::Dirty
        };
        out.push(Classified {
            wt: wt.clone(),
            branch,
            state,
        });
    }
    Ok(out)
}

fn repo_base(repo: &Path) -> String {
    repo.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The steps that remove one worktree: close its tabs, remove it, delete its branch when its
/// state allows, and prune.
pub fn plan_removal(c: &Classified, snap: Option<&Snapshot>, worktree_dir: &Path) -> Vec<Step> {
    let label = c.wt.label();
    let mut steps = Vec::new();
    let tabs: Vec<Action> = snap
        .map(|s| s.tab_ids_named(&label))
        .unwrap_or_default()
        .into_iter()
        .map(|id| Action::CloseTab { id })
        .collect();
    if !tabs.is_empty() {
        steps.push(Step::silent(tabs));
    }
    let repo = c.wt.repo.clone();
    let mut actions = vec![Action::RemoveWorktree {
        repo: repo.clone(),
        path: c.wt.path(worktree_dir),
    }];
    if let (true, Some(branch)) = (c.state.removable(), &c.branch) {
        actions.push(Action::DeleteBranch {
            repo: repo.clone(),
            branch: branch.clone(),
        });
    }
    actions.push(Action::PruneWorktrees { repo });
    steps.push(Step {
        actions,
        ok: Some(format!("- {label}")),
        fail: Some(format!("! {label} could not be removed")),
    });
    steps
}

/// Plans `worktabs done` for already selected, clean worktrees.
pub fn plan_done(
    ctx: Ctx<'_>,
    name: &str,
    wts: &[WorktreeRef],
    recorded: &Recorded,
    snap: Option<&Snapshot>,
) -> Result<Plan, PortError> {
    let classified = classify_all(ctx, wts, recorded)?;
    let mut plan = Plan {
        report: vec![format!("Worktrees called '{name}':")],
        ..Plan::default()
    };
    for c in &classified {
        let action = match c.state {
            BranchState::Open | BranchState::Dirty => {
                "remove worktree, keep branch (not merged)".to_owned()
            }
            s => format!("remove worktree and branch ({s})"),
        };
        let branch = c.branch.as_deref().unwrap_or("(detached)");
        plan.report.push(format!(
            "  {:<28} {:<40} {}",
            repo_base(&c.wt.repo),
            branch,
            action
        ));
        plan.steps.extend(plan_removal(c, snap, ctx.wd()));
    }
    plan.after.push(
        "If Claude in this tab was working in these worktrees, start a new session.".to_owned(),
    );
    Ok(plan)
}

/// The workspace repos that have a worktree folder.
pub fn prune_repos(ctx: Ctx<'_>, workspace: &Path) -> Vec<PathBuf> {
    workspace_repos(workspace, ctx.fs)
        .into_iter()
        .filter(|r| ctx.fs.is_dir(&r.join(ctx.wd())))
        .collect()
}

/// The worktrees of `repo` that live in its worktree folder, sorted by name.
pub fn worktrees_in(ctx: Ctx<'_>, repo: &Path) -> Result<Vec<WorktreeRef>, PortError> {
    let canon = canonical(repo, ctx.fs);
    let mut wts: Vec<WorktreeRef> = ctx
        .vcs
        .worktrees(repo)?
        .iter()
        .filter_map(|p| worktree_of(p, ctx.wd(), ctx.fs))
        .filter(|wt| wt.repo == canon)
        .map(|wt| WorktreeRef::new(repo, wt.name))
        .filter(|wt| ctx.fs.is_dir(&wt.path(ctx.wd())))
        .collect();
    wts.sort();
    wts.dedup();
    Ok(wts)
}

/// `worktabs prune`'s plan, with its counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrunePlan {
    pub plan: Plan,
    pub total: usize,
    pub removable: usize,
}

/// Plans `worktabs prune` across the given repos.
pub fn plan_prune(
    ctx: Ctx<'_>,
    repos: &[PathBuf],
    recorded: &Recorded,
    snap: Option<&Snapshot>,
) -> Result<PrunePlan, PortError> {
    let mut wts = Vec::new();
    for repo in repos {
        wts.extend(worktrees_in(ctx, repo)?);
    }
    let classified = classify_all(ctx, &wts, recorded)?;
    let mut out = PrunePlan {
        total: classified.len(),
        ..PrunePlan::default()
    };
    if classified.is_empty() {
        return Ok(out);
    }
    out.plan
        .report
        .push(format!("{:<28} {:<56} {}", "REPO", "WORKTREE", "STATE"));
    for c in &classified {
        let mark = if c.state.removable() {
            "remove"
        } else {
            "keep"
        };
        out.plan.report.push(format!(
            "{:<28} {:<56} {:<7} {}",
            repo_base(&c.wt.repo),
            c.wt.name,
            c.state,
            mark
        ));
        if c.state.removable() {
            out.removable += 1;
            out.plan.steps.extend(plan_removal(c, snap, ctx.wd()));
        }
    }
    out.plan.report.push(String::new());
    out.plan.report.push(format!(
        "{} of {} can go. dirty = uncommitted work, open = branch not merged.",
        out.removable, out.total
    ));
    Ok(out)
}

#[cfg(test)]
mod tests;
