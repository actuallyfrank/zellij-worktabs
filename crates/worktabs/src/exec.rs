//! Running plans, and asking before destructive ones.

use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Write};

use worktabs_core::plan::{Action, Plan};
use worktabs_git::Git;
use worktabs_zellij::Zellij;

use crate::layouts;

/// What the executor acts through.
#[derive(Debug)]
pub struct Effects<'a> {
    /// `None` outside Zellij: tab actions then fail.
    pub zellij: Option<&'a Zellij>,
    pub git: &'a Git,
}

impl Effects<'_> {
    fn run(&self, action: &Action) -> anyhow::Result<()> {
        let zellij = || {
            self.zellij
                .ok_or_else(|| anyhow::anyhow!("not inside a Zellij session"))
        };
        match action {
            Action::OpenTab { name, cwd, layout } => {
                zellij()?.new_tab(name, cwd, layouts::source(layout, layouts::WORKTREE))?;
            }
            Action::RenameTab { id, name } => zellij()?.rename_tab(*id, name)?,
            Action::CloseTab { id } => zellij()?.close_tab(*id)?,
            Action::RemoveWorktree { repo, path } => self.git.remove_worktree(repo, path)?,
            Action::DeleteBranch { repo, branch } => self.git.delete_branch(repo, branch)?,
            Action::PruneWorktrees { repo } => self.git.prune_worktrees(repo)?,
        }
        Ok(())
    }
}

/// Runs every step. A failed action ends its step and is reported; the next step still runs.
/// Returns the number of failed steps.
pub fn execute(plan: &Plan, fx: &Effects<'_>) -> usize {
    let mut failed = 0;
    for step in &plan.steps {
        match step.actions.iter().try_for_each(|a| fx.run(a)) {
            Ok(()) => {
                if let Some(ok) = &step.ok {
                    println!("{ok}");
                }
            }
            Err(e) => {
                failed += 1;
                match &step.fail {
                    Some(fail) => eprintln!("{fail}: {e:#}"),
                    None => eprintln!("worktabs: {e:#}"),
                }
            }
        }
    }
    failed
}

/// The answer to a `[y/N]` question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// No terminal to ask on (e.g. run by an agent).
    NoTerminal,
}

/// Asks `question [y/N]` on the controlling terminal.
pub fn confirm(question: &str) -> Answer {
    let Ok(tty) = OpenOptions::new().read(true).write(true).open("/dev/tty") else {
        eprintln!("No terminal to ask \"{question}\". Run this in a shell, or pass --yes.");
        return Answer::NoTerminal;
    };
    let mut out = match tty.try_clone() {
        Ok(t) => t,
        Err(_) => return Answer::NoTerminal,
    };
    match ask(question, &mut BufReader::new(tty), &mut out) {
        Ok(true) => Answer::Yes,
        _ => Answer::No,
    }
}

/// Writes `question [y/N] ` and reads one line: `y` or `Y` is yes, anything else no.
pub fn ask(question: &str, input: &mut impl BufRead, out: &mut impl Write) -> io::Result<bool> {
    write!(out, "{question} [y/N] ")?;
    out.flush()?;
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(matches!(line.trim_end_matches(['\r', '\n']), "y" | "Y"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(input: &str) -> bool {
        let mut out = Vec::new();
        let yes = ask("Go ahead?", &mut input.as_bytes(), &mut out).expect("io");
        assert_eq!(out, b"Go ahead? [y/N] ");
        yes
    }

    #[test]
    fn user_declines() {
        for input in ["n\n", "\n", "", "yes\n", "N\n", " y\n"] {
            assert!(!answer(input), "{input:?}");
        }
    }

    #[test]
    fn user_accepts() {
        assert!(answer("y\n"));
        assert!(answer("Y\r\n"));
        assert!(answer("y"));
    }
}
