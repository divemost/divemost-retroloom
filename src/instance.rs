use std::{
    fs::{self, File, TryLockError},
    io::{self, Error},
    path::Path,
};

pub fn acquire() -> io::Result<Option<File>> {
    let dir = eframe::storage_dir("Retroloom")
        .ok_or_else(|| Error::other("Cannot locate the Retroloom settings directory."))?;
    lock(&dir)
}

// Keep the file in place. The OS releases the lock even after an abnormal exit.
// Deleting it would let another process lock a different file under the same name.
fn lock(dir: &Path) -> io::Result<Option<File>> {
    fs::create_dir_all(dir)?;
    let handle = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("instance.lock"))?;
    match handle.try_lock() {
        Ok(()) => Ok(Some(handle)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_process_per_profile() {
        const CHILD_DIR: &str = "RETROLOOM_TEST_LOCK_DIR";
        if let Some(dir) = std::env::var_os(CHILD_DIR) {
            assert!(lock(Path::new(&dir)).unwrap().is_none());
            return;
        }
        let profile = tempfile::tempdir().unwrap();
        let first = lock(profile.path()).unwrap().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "instance::tests::one_process_per_profile"])
            .env(CHILD_DIR, profile.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        drop(first);
        assert!(lock(profile.path()).unwrap().is_some());
    }
}
