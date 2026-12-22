mod assets;
mod config;
mod db;
mod error;
mod geo;
mod import;
mod library;
mod media;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn main() {}

#[cfg(test)]
mod testing {
    use crate::db::Db;
    use std::path::{Path, PathBuf};

    /// A new directory that is removed when the test ends.
    pub struct Directory(PathBuf);

    impl std::ops::Deref for Directory {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn directory() -> Directory {
        let path = std::env::temp_dir().join(format!("baihu-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Directory(path)
    }

    pub struct TestDb {
        db: Db,
        _directory: Directory,
    }

    impl std::ops::Deref for TestDb {
        type Target = Db;
        fn deref(&self) -> &Db {
            &self.db
        }
    }

    pub fn database() -> TestDb {
        let directory = directory();
        TestDb { db: Db::open(&directory.join("test.db")).unwrap(), _directory: directory }
    }
}
