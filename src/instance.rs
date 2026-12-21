use retroloom::storage;
use std::{fs::File, io};

pub fn acquire() -> io::Result<Option<File>> {
    let dir = eframe::storage_dir("Retroloom")
        .ok_or_else(|| io::Error::other("Cannot locate the Retroloom settings directory."))?;
    storage::try_lock(&dir, "instance.lock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn one_process_per_profile() {
        const CHILD_DIR: &str = "RETROLOOM_TEST_LOCK_DIR";
        if let Some(dir) = std::env::var_os(CHILD_DIR) {
            assert!(
                storage::try_lock(Path::new(&dir), "instance.lock")
                    .unwrap()
                    .is_none()
            );
            return;
        }
        let profile = tempfile::tempdir().unwrap();
        let first = storage::try_lock(profile.path(), "instance.lock")
            .unwrap()
            .unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "instance::tests::one_process_per_profile"])
            .env(CHILD_DIR, profile.path())
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
        drop(first);
        assert!(
            storage::try_lock(profile.path(), "instance.lock")
                .unwrap()
                .is_some()
        );
    }
}
