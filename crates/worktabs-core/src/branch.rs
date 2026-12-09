//! Branch state: whether a worktree's branch can be removed without losing work.

use std::fmt;
use std::path::Path;

use crate::ports::{PortError, Upstreams, Vcs};

/// What `prune` and `done` think of a worktree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchState {
    /// Uncommitted or untracked files.
    Dirty,
    /// Pushed, and every commit is in the default branch.
    Merged,
    /// Never pushed, and no commits beyond the default branch.
    Empty,
    /// Its remote branch was deleted, and no work would be lost.
    Gone,
    /// Anything else: keep it.
    Open,
}

impl BranchState {
    /// Whether the worktree and its branch can go.
    pub fn removable(self) -> bool {
        matches!(self, Self::Merged | Self::Empty | Self::Gone)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dirty => "dirty",
            Self::Merged => "merged",
            Self::Empty => "empty",
            Self::Gone => "gone",
            Self::Open => "open",
        }
    }
}

impl fmt::Display for BranchState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

/// The facts about one worktree's branch that decide its state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchFacts {
    /// The branch checked out; `None` when detached.
    pub branch: Option<String>,
    pub dirty: bool,
    /// The tip is contained in the default branch.
    pub in_default: bool,
    /// An upstream is configured and its ref exists.
    pub has_upstream: bool,
    /// An upstream is configured but its ref was deleted.
    pub upstream_gone: bool,
    /// The tip is contained in the upstream's tip recorded before the fetch.
    pub pushed: bool,
    /// Merging the tip into the default branch would change nothing.
    pub merge_noop: bool,
}

/// Classifies a worktree from its facts.
pub fn classify(f: &BranchFacts) -> BranchState {
    if f.dirty {
        return BranchState::Dirty;
    }
    if f.branch.is_none() {
        return BranchState::Open;
    }
    if f.in_default {
        return if f.has_upstream {
            BranchState::Merged
        } else {
            BranchState::Empty
        };
    }
    if f.upstream_gone && (f.pushed || f.merge_noop) {
        return BranchState::Gone;
    }
    BranchState::Open
}

/// The default branch: `origin/HEAD`, else the first of `origin/main`, `origin/master`, `main`,
/// `master` that exists.
pub fn select_default_branch(
    origin_head: Option<String>,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    origin_head.or_else(|| {
        ["origin/main", "origin/master", "main", "master"]
            .into_iter()
            .find(|r| exists(r))
            .map(str::to_owned)
    })
}

/// The default branch of a repo, read through `vcs`.
pub fn default_branch(vcs: &dyn Vcs, repo: &Path) -> Option<String> {
    select_default_branch(vcs.origin_head(repo), |r| vcs.ref_exists(repo, r))
}

/// Gathers the facts for a clean worktree's branch.
///
/// `recorded` is the upstream information read before `git fetch --prune`; `current` is read
/// after it. Without a fetch, both are the same.
pub fn gather_facts(
    vcs: &dyn Vcs,
    repo: &Path,
    branch: Option<String>,
    default: Option<&str>,
    recorded: &Upstreams,
    current: &Upstreams,
) -> Result<BranchFacts, PortError> {
    let mut f = BranchFacts {
        branch,
        ..BranchFacts::default()
    };
    let Some(branch) = f.branch.clone() else {
        return Ok(f);
    };
    let tip = format!("refs/heads/{branch}");

    if let Some(default) = default {
        f.in_default = vcs.is_ancestor(repo, &tip, default)?;
    }
    let now = current.get(&branch);
    f.has_upstream = now.is_some_and(|u| u.upstream.is_some() && !u.gone);
    f.upstream_gone = now.is_some_and(|u| u.upstream.is_some() && u.gone);

    if f.upstream_gone && !f.in_default {
        if let Some(oid) = recorded.get(&branch).and_then(|u| u.oid.as_deref()) {
            f.pushed = vcs.is_ancestor(repo, &tip, oid)?;
        }
        if !f.pushed {
            if let Some(default) = default {
                f.merge_noop = vcs.merge_is_noop(repo, default, &tip)?;
            }
        }
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::fakes::FakeVcs;
    use crate::ports::UpstreamInfo;

    fn facts() -> BranchFacts {
        BranchFacts {
            branch: Some("b".into()),
            ..BranchFacts::default()
        }
    }

    #[test]
    fn merged_branch() {
        assert_eq!(
            classify(&BranchFacts {
                in_default: true,
                has_upstream: true,
                ..facts()
            }),
            BranchState::Merged
        );
    }

    #[test]
    fn squash_merged_and_deleted_remote() {
        assert_eq!(
            classify(&BranchFacts {
                upstream_gone: true,
                pushed: true,
                ..facts()
            }),
            BranchState::Gone
        );
    }

    #[test]
    fn commits_added_after_the_remote_was_deleted() {
        assert_eq!(
            classify(&BranchFacts {
                upstream_gone: true,
                ..facts()
            }),
            BranchState::Open
        );
    }

    #[test]
    fn remote_pruned_earlier_content_already_merged() {
        assert_eq!(
            classify(&BranchFacts {
                upstream_gone: true,
                merge_noop: true,
                ..facts()
            }),
            BranchState::Gone
        );
    }

    #[test]
    fn never_committed() {
        assert_eq!(
            classify(&BranchFacts {
                in_default: true,
                ..facts()
            }),
            BranchState::Empty
        );
    }

    #[test]
    fn unmerged_work() {
        assert_eq!(classify(&facts()), BranchState::Open);
        assert_eq!(
            classify(&BranchFacts {
                has_upstream: true,
                ..facts()
            }),
            BranchState::Open
        );
    }

    #[test]
    fn uncommitted_files() {
        assert_eq!(
            classify(&BranchFacts {
                dirty: true,
                in_default: true,
                ..facts()
            }),
            BranchState::Dirty
        );
    }

    #[test]
    fn detached_head_is_kept() {
        assert_eq!(
            classify(&BranchFacts {
                branch: None,
                in_default: true,
                ..facts()
            }),
            BranchState::Open
        );
    }

    #[test]
    fn removable_states() {
        use BranchState::*;
        let r: Vec<_> = [Dirty, Merged, Empty, Gone, Open]
            .into_iter()
            .filter(|s| s.removable())
            .collect();
        assert_eq!(r, vec![Merged, Empty, Gone]);
        assert_eq!(format!("{:<7}|", Gone), "gone   |");
    }

    #[test]
    fn default_branch_prefers_origin_head() {
        assert_eq!(
            select_default_branch(Some("origin/trunk".into()), |_| true).as_deref(),
            Some("origin/trunk")
        );
    }

    #[test]
    fn no_origin_head_falls_back() {
        assert_eq!(
            select_default_branch(None, |r| r == "main").as_deref(),
            Some("main")
        );
        assert_eq!(
            select_default_branch(None, |r| r == "main" || r == "origin/master").as_deref(),
            Some("origin/master")
        );
        assert_eq!(select_default_branch(None, |_| false), None);
    }

    fn up(gone: bool, oid: Option<&str>) -> UpstreamInfo {
        UpstreamInfo {
            upstream: Some("refs/remotes/origin/b".into()),
            gone,
            oid: oid.map(str::to_owned),
        }
    }

    #[test]
    fn gather_uses_recorded_upstream() {
        let repo = PathBuf::from("/r");
        let mut vcs = FakeVcs::new();
        vcs.ancestry
            .insert((repo.clone(), "refs/heads/b".into(), "abc".into()));
        let recorded = [("b".to_owned(), up(false, Some("abc")))].into();
        let current = [("b".to_owned(), up(true, None))].into();
        let f = gather_facts(
            &vcs,
            &repo,
            Some("b".into()),
            Some("main"),
            &recorded,
            &current,
        )
        .expect("facts");
        assert!(f.upstream_gone && f.pushed && !f.has_upstream);
        assert_eq!(classify(&f), BranchState::Gone);
    }

    #[test]
    fn gather_unpushed_after_delete() {
        let repo = PathBuf::from("/r");
        let vcs = FakeVcs::new();
        let recorded = [("b".to_owned(), up(false, Some("abc")))].into();
        let current = [("b".to_owned(), up(true, None))].into();
        let f = gather_facts(
            &vcs,
            &repo,
            Some("b".into()),
            Some("main"),
            &recorded,
            &current,
        )
        .expect("facts");
        assert_eq!(classify(&f), BranchState::Open);
    }

    #[test]
    fn gather_pruned_earlier_but_merged() {
        let repo = PathBuf::from("/r");
        let mut vcs = FakeVcs::new();
        vcs.noop.insert((repo.clone(), "refs/heads/b".into()));
        let both: Upstreams = [("b".to_owned(), up(true, None))].into();
        let f =
            gather_facts(&vcs, &repo, Some("b".into()), Some("main"), &both, &both).expect("facts");
        assert_eq!(classify(&f), BranchState::Gone);
    }

    #[test]
    fn gather_merged_and_empty() {
        let repo = PathBuf::from("/r");
        let mut vcs = FakeVcs::new();
        vcs.ancestry
            .insert((repo.clone(), "refs/heads/b".into(), "main".into()));
        let with: Upstreams = [("b".to_owned(), up(false, Some("x")))].into();
        let f =
            gather_facts(&vcs, &repo, Some("b".into()), Some("main"), &with, &with).expect("facts");
        assert_eq!(classify(&f), BranchState::Merged);
        let none = Upstreams::new();
        let f =
            gather_facts(&vcs, &repo, Some("b".into()), Some("main"), &none, &none).expect("facts");
        assert_eq!(classify(&f), BranchState::Empty);
    }
}
