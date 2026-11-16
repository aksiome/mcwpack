//! Destinations the packaged world is written to.

pub use self::dir::DirOutput;
pub use self::zip::ZipOutput;
pub(crate) use self::zip::zip_dir;

mod dir;
mod zip;

use std::path::Path;

use anyhow::Result;
use ignore::WalkBuilder;

/// Where packaged files are written. Implementations must accept concurrent writes.
pub trait Output: Send + Sync {
    /// Location of the output on disk (if any).
    fn path(&self) -> Option<&Path>;

    /// Copy a file into the output.
    fn copy(&self, from: &Path, to: &Path) -> Result<()> {
        self.write(to, &std::fs::read(from)?)
    }

    /// Write a file into the output.
    fn write(&self, file: &Path, contents: &[u8]) -> Result<()>;

    /// Flush and close the output.
    fn finish(self) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }

    /// Recursively copy the files of a directory into the output.
    fn copy_dir_recursive(&self, from: &Path, to: &Path) -> Result<()> {
        for entry in WalkBuilder::new(from).same_file_system(true).build() {
            let entry = entry?;
            if entry.file_type().is_some_and(|t| t.is_file()) {
                self.copy(entry.path(), &to.join(entry.path().strip_prefix(from)?))?;
            }
        }

        Ok(())
    }
}
