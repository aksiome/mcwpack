//! Packaging tasks, one per kind of file found in the world.

mod datapack;
mod extra;
mod file;
mod level;
mod region;
mod resourcepack;
mod scoreboard;

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::config::ExtraEntry;
use crate::output::Output;
use crate::packager::Packager;

/// A file or directory located inside the world.
#[derive(Clone, Debug)]
pub struct WorldPath {
    /// Absolute path on disk.
    pub src: PathBuf,
    /// Path relative to the world root (also used as the output path).
    pub rel: PathBuf,
}

#[derive(Clone, Debug)]
/// A unit of work: one world file (or directory) or one extra input.
pub enum Task {
    Datapack(WorldPath),
    File(WorldPath),
    Level(WorldPath),
    Region(WorldPath),
    Scoreboard(WorldPath),
    Extra(ExtraEntry),
    Resourcepack(PathBuf),
}

impl Task {
    /// Path shown in logs.
    pub fn path(&self) -> &Path {
        match self {
            Self::Datapack(p) | Self::File(p) | Self::Level(p) | Self::Region(p) | Self::Scoreboard(p) => &p.rel,
            Self::Extra(extra) => extra.source(),
            Self::Resourcepack(path) => path,
        }
    }

    /// Detect the task for a path found inside the world.
    pub fn detect(world: &Path, src: &Path) -> Option<Self> {
        let rel = src.strip_prefix(world).ok()?;
        if rel.as_os_str().is_empty() {
            return None;
        }
        let path = WorldPath { src: src.to_owned(), rel: rel.to_owned() };

        if rel.starts_with("datapacks") && rel.components().count() == 2 {
            Some(Self::Datapack(path))
        } else if !src.is_file() {
            None
        } else if rel.extension().is_some_and(|ext| ext == "mca") {
            Some(Self::Region(path))
        } else if rel.file_name().is_some_and(|name| name == "scoreboard.dat") {
            Some(Self::Scoreboard(path))
        } else if rel == Path::new("level.dat") {
            Some(Self::Level(path))
        } else {
            Some(Self::File(path))
        }
    }
}

impl<O: Output> Packager<O> {
    pub(crate) fn run_task(&self, task: &Task) -> Result<()> {
        match task {
            Task::Datapack(path) => self.package_datapack(path),
            Task::File(path) => self.package_file(path),
            Task::Level(path) => self.package_level(path),
            Task::Region(path) => self.package_region(path),
            Task::Scoreboard(path) => self.package_scoreboard(path),
            Task::Extra(extra) => self.package_extra(extra),
            Task::Resourcepack(path) => self.package_resourcepack(path),
        }
    }

    /// Output path of a world relative path (prefixed by the configured dirname).
    fn output(&self, rel: &Path) -> PathBuf {
        match &self.config.dirname {
            Some(dirname) => dirname.join(rel),
            None => rel.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{PathExt, tempdir};

    fn kind(task: Option<Task>) -> &'static str {
        match task {
            None => "none",
            Some(Task::Datapack(_)) => "datapack",
            Some(Task::File(_)) => "file",
            Some(Task::Level(_)) => "level",
            Some(Task::Region(_)) => "region",
            Some(Task::Scoreboard(_)) => "scoreboard",
            Some(Task::Extra(_)) => "extra",
            Some(Task::Resourcepack(_)) => "resourcepack",
        }
    }

    #[test]
    fn detect_classifies_world_files() {
        let tmp = tempdir().unwrap();
        let world = tmp.path();
        let cases = [
            (world.file("level.dat", b""), "level"),
            (world.file("data/minecraft/scoreboard.dat", b""), "scoreboard"),
            (world.file("data/scoreboard.dat", b""), "scoreboard"),
            (world.file("dimensions/minecraft/overworld/region/r.0.0.mca", b""), "region"),
            (world.file("poi/r.0.0.mca", b""), "region"),
            (world.file("data/minecraft/maps/1.dat", b""), "file"),
            (world.file("icon.png", b""), "file"),
            // only the root level.dat is a level
            (world.file("backup/level.dat", b""), "file"),
            // datapacks are matched as a whole, archived or not
            (world.dir("datapacks/mypack"), "datapack"),
            (world.file("datapacks/other.zip", b""), "datapack"),
            // directories are walked into, not packaged
            (world.dir("datapacks"), "none"),
            (world.dir("region"), "none"),
            (world.to_path_buf(), "none"),
        ];

        for (path, expected) in cases {
            assert_eq!(kind(Task::detect(world, &path)), expected, "{}", path.display());
        }
    }

    #[test]
    fn detect_keeps_path_relative_to_world() {
        let tmp = tempdir().unwrap();
        let world = tmp.path();
        let src = world.file("dimensions/minecraft/overworld/region/r.0.0.mca", b"");
        let Some(Task::Region(path)) = Task::detect(world, &src) else { panic!() };
        assert_eq!(path.src, src);
        assert_eq!(path.rel, Path::new("dimensions/minecraft/overworld/region/r.0.0.mca"));
    }

    #[test]
    fn detect_ignores_paths_outside_world() {
        let (world, other) = (tempdir().unwrap(), tempdir().unwrap());
        assert!(Task::detect(world.path(), &other.path().file("level.dat", b"")).is_none());
    }
}
