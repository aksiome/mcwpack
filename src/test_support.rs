//! Helpers shared by unit tests.

use std::path::{Path, PathBuf};

pub use tempfile::tempdir;

/// Shortcuts to create test files under a directory.
pub trait PathExt {
    /// Create a file (and its parent directories), returning its path.
    fn file(&self, rel: &str, contents: &[u8]) -> PathBuf;
    /// Create a directory (and its parents), returning its path.
    fn dir(&self, rel: &str) -> PathBuf;
}

impl PathExt for Path {
    fn file(&self, rel: &str, contents: &[u8]) -> PathBuf {
        let path = self.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn dir(&self, rel: &str) -> PathBuf {
        let path = self.join(rel);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}
