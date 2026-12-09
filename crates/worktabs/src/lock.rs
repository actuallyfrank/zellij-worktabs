//! The per-session lock that keeps concurrent hook runs from opening the same tab twice.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::env::var;

/// How long a hook run waits for the lock before skipping tab creation.
pub const TIMEOUT: Duration = Duration::from_secs(3);

/// `$XDG_RUNTIME_DIR/worktabs/<session>.lock`, else `$TMPDIR/worktabs-<uid>/<session>.lock`.
fn path(session: &str) -> PathBuf {
    let dir = match var("XDG_RUNTIME_DIR") {
        Some(d) => PathBuf::from(d).join("worktabs"),
        None => std::env::temp_dir().join(format!("worktabs-{}", uid())),
    };
    let file: String = session
        .chars()
        .map(|c| if c == '/' || c == '\0' { '_' } else { c })
        .collect();
    dir.join(format!("{file}.lock"))
}

#[allow(unsafe_code)]
fn uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// Holds the lock until dropped. The lock is advisory: it goes away with the process.
#[derive(Debug)]
pub struct TabLock(#[allow(dead_code)] File);

/// Takes the session's tab lock, waiting at most `timeout`. `Ok(None)` on timeout.
pub fn acquire(session: &str, timeout: Duration) -> io::Result<Option<TabLock>> {
    let path = path(session);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(TabLock(file))),
            Err(TryLockError::WouldBlock) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(25))
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_holder_times_out_until_released() {
        let session = format!("worktabs-test-{}", std::process::id());
        let first = acquire(&session, TIMEOUT).expect("io").expect("free");
        let start = Instant::now();
        assert!(acquire(&session, Duration::from_millis(100))
            .expect("io")
            .is_none());
        assert!(start.elapsed() >= Duration::from_millis(100));
        drop(first);
        assert!(acquire(&session, Duration::from_millis(100))
            .expect("io")
            .is_some());
        // Deleting the lock file between runs changes nothing.
        let _ = std::fs::remove_file(path(&session));
        assert!(acquire(&session, Duration::from_millis(100))
            .expect("io")
            .is_some());
    }

    #[test]
    fn session_names_cannot_escape_the_dir() {
        let p = path("a/../b");
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("a_.._b.lock"));
    }
}
