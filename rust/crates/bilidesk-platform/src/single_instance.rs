//! Single-instance guard based on an exclusive lock file (`create_new`).
//!
//! The lock file lives in the data directory (`bilidesk.lock`) and holds the PID.
//! It is removed on drop. A stale file left by a crash blocks the next launch, same
//! conservative behaviour as the upstream guard unless the caller cleans it.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Holds the lock for as long as it is alive.
#[derive(Debug)]
pub struct SingleInstanceLock {
    path: PathBuf,
}

impl SingleInstanceLock {
    /// Try to acquire the lock. `Ok(None)` means another instance holds it.
    pub fn acquire(lock_path: &Path) -> std::io::Result<Option<Self>> {
        if let Some(parent) = lock_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match OpenOptions::new().write(true).create_new(true).open(lock_path) {
            Ok(mut f) => {
                let _ = write!(f, "{}", std::process::id());
                Ok(Some(Self {
                    path: lock_path.to_path_buf(),
                }))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SingleInstanceLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_is_rejected_until_first_drops() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("bilidesk.lock");
        let first = SingleInstanceLock::acquire(&path).unwrap();
        assert!(first.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), std::process::id().to_string());

        assert!(SingleInstanceLock::acquire(&path).unwrap().is_none());

        drop(first);
        assert!(!path.exists());
        let again = SingleInstanceLock::acquire(&path).unwrap();
        assert!(again.is_some());
    }
}
