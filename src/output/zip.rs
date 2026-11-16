use std::fs::File;
use std::io::{Cursor, Seek, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use anyhow::Result;
use zip::write::{PreparedZipFile, SimpleFileOptions};
use zip::{CompressionMethod, ZipWriter};

use super::Output;

/// Writes the packaged world into a zip archive.
pub struct ZipOutput<W: Write + Seek> {
    path: Option<PathBuf>,
    writer: Mutex<ZipWriter<W>>,
}

impl ZipOutput<File> {
    /// Create (or truncate) the zip archive at `path`.
    pub fn create(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        Ok(Self {
            path: Some(path.to_owned()),
            writer: Mutex::new(ZipWriter::new(File::create(path)?)),
        })
    }
}

impl ZipOutput<Cursor<Vec<u8>>> {
    pub(crate) fn in_memory() -> Self {
        Self { path: None, writer: Mutex::new(ZipWriter::new(Cursor::new(vec![]))) }
    }

    pub(crate) fn into_bytes(self) -> Result<Vec<u8>> {
        Ok(self.writer.into_inner().unwrap().finish()?.into_inner())
    }
}

/// Zip the files of a directory in memory.
pub(crate) fn zip_dir(dir: &Path) -> Result<Vec<u8>> {
    let output = ZipOutput::in_memory();
    output.copy_dir_recursive(dir, Path::new(""))?;
    output.into_bytes()
}

/// Zip entry names always use `/` as separator.
fn entry_name(path: &Path) -> String {
    path.components().filter_map(|c| match c {
        Component::Normal(name) => Some(name.to_string_lossy()),
        _ => None,
    }).collect::<Vec<_>>().join("/")
}

impl<W: Write + Seek + Send + Sync> Output for ZipOutput<W> {
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn write(&self, file: &Path, contents: &[u8]) -> Result<()> {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9));
        // compress outside of the lock so files are compressed in parallel
        let prepared = PreparedZipFile::from_data(entry_name(file), options, contents)?;

        Ok(self.writer.lock().unwrap().add_prepared_file(prepared)?)
    }

    fn finish(self) -> Result<()> {
        self.writer.into_inner().unwrap().finish()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use rayon::prelude::*;

    use super::*;
    use crate::test_support::{PathExt, tempdir};

    #[test]
    fn entry_names_use_forward_slashes() {
        assert_eq!(entry_name(Path::new("a/b/c.dat")), "a/b/c.dat");
        assert_eq!(entry_name(Path::new("./a/./b")), "a/b");
        assert_eq!(entry_name(&Path::new("dir").join("sub").join("f.txt")), "dir/sub/f.txt");
        #[cfg(windows)]
        assert_eq!(entry_name(Path::new(r"a\b\c.dat")), "a/b/c.dat");
    }

    #[test]
    fn parallel_writes_produce_a_valid_archive() {
        let output = ZipOutput::in_memory();
        (0..200).into_par_iter().for_each(|i| {
            output.write(Path::new(&format!("dir/{i}.txt")), i.to_string().repeat(100).as_bytes()).unwrap();
        });

        let mut archive = ::zip::ZipArchive::new(Cursor::new(output.into_bytes().unwrap())).unwrap();
        assert_eq!(archive.len(), 200);
        for i in [0, 57, 199] {
            let mut contents = String::new();
            archive.by_name(&format!("dir/{i}.txt")).unwrap().read_to_string(&mut contents).unwrap();
            assert_eq!(contents, i.to_string().repeat(100));
        }
    }

    #[test]
    fn zip_dir_keeps_structure_and_skips_dirs() {
        let tmp = tempdir().unwrap();
        let pack = tmp.path().dir("pack");
        pack.file("pack.mcmeta", b"{}");
        pack.file("data/ns/function/load.mcfunction", b"say hi");
        pack.dir("empty");

        let archive = ::zip::ZipArchive::new(Cursor::new(zip_dir(&pack).unwrap())).unwrap();
        let mut names: Vec<_> = archive.file_names().map(|n| n.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["data/ns/function/load.mcfunction", "pack.mcmeta"]);
    }
}
