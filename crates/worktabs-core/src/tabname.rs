//! Tab names: `<repo basename>:<worktree name>` for worktree tabs.

use std::path::Path;

/// The tab name for worktree `name` of `repo`.
pub fn label(repo: &Path, name: &str) -> String {
    let base = repo
        .file_name()
        .map(|b| b.to_string_lossy())
        .unwrap_or_default();
    format!("{base}:{name}")
}

/// Whether a tab still has Zellij's default name, `Tab #<n>`.
pub fn is_default_name(name: &str) -> bool {
    name.strip_prefix("Tab #")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A tab name split into repo and worktree name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedLabel<'a> {
    pub repo: &'a str,
    pub name: &'a str,
    /// Whether `repo` is one of the known workspace repos.
    pub known_repo: bool,
}

/// Splits a tab name at the longest known repo name followed by `:`; when none fits, at the
/// first `:`. `None` when the name has no `:`.
pub fn parse_label<'a>(label: &'a str, repos: &[String]) -> Option<ParsedLabel<'a>> {
    let mut known: Vec<&String> = repos.iter().collect();
    known.sort_by_key(|r| std::cmp::Reverse(r.len()));
    for repo in known {
        if let Some(name) = label
            .strip_prefix(repo.as_str())
            .and_then(|r| r.strip_prefix(':'))
        {
            if !name.is_empty() {
                return Some(ParsedLabel {
                    repo: &label[..repo.len()],
                    name,
                    known_repo: true,
                });
            }
        }
    }
    label.split_once(':').map(|(repo, name)| ParsedLabel {
        repo,
        name,
        known_repo: false,
    })
}

/// The feature name of a tab: the worktree name of a `<repo>:<name>` tab, else the part after
/// the first `:`, else the whole name. `None` for a default name.
pub fn feature_name(tab_name: &str, repos: &[String]) -> Option<String> {
    if is_default_name(tab_name) {
        return None;
    }
    let feature = parse_label(tab_name, repos).map_or(tab_name, |p| p.name);
    (!feature.is_empty()).then(|| feature.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repos(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn tab_label() {
        assert_eq!(label(Path::new("/w/api"), "login"), "api:login");
    }

    #[test]
    fn default_names() {
        assert!(is_default_name("Tab #3"));
        assert!(is_default_name("Tab #12"));
        assert!(!is_default_name("Tab #"));
        assert!(!is_default_name("Tab #3a"));
        assert!(!is_default_name("feat-x"));
    }

    #[test]
    fn claudes_renamed_tab() {
        assert_eq!(
            feature_name("feat-x", &repos(&["repo-a"])).as_deref(),
            Some("feat-x")
        );
    }

    #[test]
    fn worktree_tab() {
        assert_eq!(
            feature_name("repo-a:feat-x", &repos(&["repo-a"])).as_deref(),
            Some("feat-x")
        );
    }

    #[test]
    fn unknown_prefix_splits_at_first_colon() {
        assert_eq!(
            feature_name("notes:todo:x", &repos(&["repo-a"])).as_deref(),
            Some("todo:x")
        );
    }

    #[test]
    fn repo_name_containing_a_colon() {
        assert_eq!(
            feature_name("a:b:feat-x", &repos(&["a", "a:b"])).as_deref(),
            Some("feat-x")
        );
        let p = parse_label("a:b:feat-x", &repos(&["a:b"])).expect("parses");
        assert_eq!(
            p,
            ParsedLabel {
                repo: "a:b",
                name: "feat-x",
                known_repo: true
            }
        );
    }

    #[test]
    fn default_tab_name() {
        assert_eq!(feature_name("Tab #3", &repos(&[])), None);
    }

    #[test]
    fn unrelated_colon_tab_is_unknown() {
        let p = parse_label("notes:todo", &repos(&["repo-a"])).expect("parses");
        assert!(!p.known_repo);
        assert_eq!(parse_label("plain", &repos(&[])), None);
    }
}
