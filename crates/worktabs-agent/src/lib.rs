//! Agent hooks: turn an agent's hook payload into a [`HookEvent`].

use std::path::PathBuf;

use serde_json::Value;
pub use worktabs_core::plan::HookEvent;

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("hook payload is not valid JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("hook payload is not a JSON object")]
    NotAnObject,
}

/// An agent whose tool calls the hook follows.
pub trait AgentHook {
    /// Parses one hook payload (stdin of the hook command).
    fn parse(&self, payload: &str) -> Result<HookEvent, AgentError>;
}

/// Claude Code's `PostToolUse` hook.
#[derive(Debug, Clone, Copy, Default)]
pub struct Claude;

impl AgentHook for Claude {
    /// Reads `tool_name`, `cwd`, `tool_input.file_path` and `tool_response.worktreePath`.
    /// Fields of another type than expected are ignored.
    fn parse(&self, payload: &str) -> Result<HookEvent, AgentError> {
        let v: Value = serde_json::from_str(payload)?;
        if !v.is_object() {
            return Err(AgentError::NotAnObject);
        }
        let s = |ptr: &str| {
            v.pointer(ptr)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        let cwd = s("/cwd").map(PathBuf::from);
        let mut paths: Vec<PathBuf> = Vec::new();
        for p in [
            s("/cwd"),
            s("/tool_input/file_path"),
            s("/tool_response/worktreePath"),
        ]
        .into_iter()
        .flatten()
        {
            let p = PathBuf::from(p);
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        Ok(HookEvent {
            tool: s("/tool_name").unwrap_or_default().to_owned(),
            cwd,
            paths,
        })
    }
}
