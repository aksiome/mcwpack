//! Packaging configuration (`mcwpack.yaml`).

use std::path::{Path, PathBuf};

use anyhow::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::overrides::{Override, OverrideBuilder};
use serde::Deserialize;

/// Config file as written by the user.
#[derive(Debug, Deserialize)]
struct RawConfig {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    dirname: Option<PathBuf>,
    #[serde(default)]
    extra_entries: Vec<ExtraEntry>,
    #[serde(default)]
    resourcepack: Option<PathBuf>,
    #[serde(default)]
    reset_player: bool,
    #[serde(default)]
    zip_datapacks: bool,
    #[serde(default)]
    clean_chunks: bool,
    #[serde(default = "ignored_blocks")]
    ignored_blocks: Vec<String>,
    #[serde(default)]
    accepted_scores: Vec<String>,
    #[serde(default)]
    accepted_objectives: Vec<String>,
    accepted_entries: Vec<String>,
}

fn ignored_blocks() -> Vec<String> {
    vec!["minecraft:air".to_owned()]
}

/// A file or directory from outside the world added to the package.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum ExtraEntry {
    /// Added at the root of the package under its own name.
    Short(PathBuf),
    /// Added at `target` in the package.
    Full { source: PathBuf, target: PathBuf },
}

impl ExtraEntry {
    pub fn source(&self) -> &Path {
        match self {
            Self::Short(path) | Self::Full { source: path, .. } => path,
        }
    }

    pub fn target(&self) -> PathBuf {
        match self {
            Self::Short(path) => PathBuf::from(path.file_name().unwrap_or_default()),
            Self::Full { target, .. } => target.to_owned(),
        }
    }

    /// Resolve the source path relative to `base`.
    fn resolve(&self, base: &Path) -> std::io::Result<Self> {
        let source = base.join(self.source()).canonicalize()?;
        Ok(match self {
            Self::Short(_) => Self::Short(source),
            Self::Full { target, .. } => Self::Full { source, target: target.to_owned() },
        })
    }
}

/// Resolved config, relative paths are resolved against the config file directory.
#[derive(Debug)]
pub struct Config {
    pub name: Option<String>,
    pub dirname: Option<PathBuf>,
    pub extra_entries: Vec<ExtraEntry>,
    pub resourcepack: Option<PathBuf>,
    pub reset_player: bool,
    pub zip_datapacks: bool,
    pub clean_chunks: bool,
    pub ignored_blocks: Vec<String>,
    pub accepted_scores: GlobSet,
    pub accepted_objectives: GlobSet,
    accepted_entries: Vec<String>,
}

fn build_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut globset = GlobSetBuilder::new();
    for pattern in patterns {
        globset.add(Glob::new(pattern)?);
    }
    Ok(globset.build()?)
}

impl Config {
    /// The default (documented) config file.
    pub const DEFAULT: &'static str = include_str!("../config.yaml");

    /// Parse a config, resolving relative paths against `base`.
    pub fn parse(contents: &str, base: &Path) -> Result<Self> {
        let raw: RawConfig = serde_yaml_ng::from_str(contents)?;

        let config = Self {
            extra_entries: raw.extra_entries.iter().filter_map(|entry| {
                entry.resolve(base).map_err(|err| {
                    log::warn!("could not read extra entry ({err}) [{}]", entry.source().display())
                }).ok()
            }).collect(),
            resourcepack: raw.resourcepack.and_then(|path| {
                base.join(&path).canonicalize().map_err(|err| {
                    log::warn!("could not read resourcepack ({err}) [{}]", path.display())
                }).ok()
            }),
            accepted_scores: build_globset(&raw.accepted_scores)?,
            accepted_objectives: build_globset(&raw.accepted_objectives)?,
            accepted_entries: raw.accepted_entries,
            name: raw.name,
            dirname: raw.dirname,
            reset_player: raw.reset_player,
            zip_datapacks: raw.zip_datapacks,
            clean_chunks: raw.clean_chunks,
            ignored_blocks: raw.ignored_blocks,
        };
        // validate patterns early
        config.accepted_entries(base)?;

        Ok(config)
    }

    /// Accepted entries matcher rooted at the given world directory.
    pub(crate) fn accepted_entries(&self, world: &Path) -> Result<Override> {
        let mut overrides = OverrideBuilder::new(world);
        for pattern in &self.accepted_entries {
            overrides.add(pattern)?;
        }
        Ok(overrides.build()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{PathExt, tempdir};

    const DEFAULT: &str = Config::DEFAULT;

    #[test]
    fn default_config_parses() {
        let config = Config::parse(DEFAULT, Path::new(".")).unwrap();
        assert_eq!(config.name, None);
        assert!(config.reset_player && config.zip_datapacks && config.clean_chunks);
        assert_eq!(config.ignored_blocks, ["minecraft:air"]);
        assert!(config.extra_entries.is_empty());
        assert!(config.resourcepack.is_none());
    }

    #[test]
    fn missing_options_use_defaults() {
        let config = Config::parse("accepted_entries: []", Path::new(".")).unwrap();
        assert!(!config.reset_player && !config.zip_datapacks && !config.clean_chunks);
        assert_eq!(config.ignored_blocks, ["minecraft:air"]);
        assert!(config.accepted_scores.is_empty());
    }

    #[test]
    fn accepted_entries_is_required() {
        assert!(Config::parse("name: test", Path::new(".")).is_err());
    }

    #[test]
    fn invalid_patterns_are_rejected() {
        assert!(Config::parse("accepted_entries: []\naccepted_scores: ['[']", Path::new(".")).is_err());
        assert!(Config::parse("accepted_entries: ['[']", Path::new(".")).is_err());
    }

    #[test]
    fn default_entries_accept_both_layouts() {
        let tmp = tempdir().unwrap();
        let world = tmp.path();
        let matcher = Config::parse(DEFAULT, world).unwrap().accepted_entries(world).unwrap();
        let accepted = |rel: &str| matcher.matched(world.join(rel), false).is_whitelist();

        for rel in [
            "level.dat",
            "icon.png",
            "datapacks/pack.zip",
            // 26.1+
            "data/minecraft/scoreboard.dat",
            "data/minecraft/maps/1.dat",
            "data/ns/command_storage.dat",
            "dimensions/minecraft/overworld/region/r.0.0.mca",
            "dimensions/minecraft/overworld/entities/r.0.0.mca",
            "dimensions/minecraft/overworld/poi/r.0.0.mca",
            "dimensions/minecraft/overworld/data/minecraft/raids.dat",
            // legacy
            "data/scoreboard.dat",
            "region/r.0.0.mca",
            "entities/r.0.0.mca",
            "poi/r.0.0.mca",
        ] {
            assert!(accepted(rel), "{rel} should be accepted");
        }

        for rel in [
            "session.lock",
            "level.dat_old",
            "players/data/uuid.dat",
            "playerdata/uuid.dat",
            "dimensions/minecraft/the_nether/region/r.0.0.mca",
            "DIM-1/region/r.0.0.mca",
            "mcwpack.yaml",
        ] {
            assert!(!accepted(rel), "{rel} should be rejected");
        }
    }

    #[test]
    fn relative_paths_resolve_against_base() {
        let tmp = tempdir().unwrap();
        let base = tmp.path();
        base.dir("pack");
        base.file("Readme.md", b"");
        base.dir("docs");

        let config = Config::parse(concat!(
            "resourcepack: pack\n",
            "extra_entries:\n",
            "  - Readme.md\n",
            "  - source: docs\n",
            "    target: out/docs\n",
            "  - missing.txt\n",
            "accepted_entries: []\n",
        ), base).unwrap();

        assert_eq!(config.resourcepack, Some(base.join("pack").canonicalize().unwrap()));
        // missing entries are dropped with a warning
        assert_eq!(config.extra_entries.len(), 2);
        assert_eq!(config.extra_entries[0].target(), Path::new("Readme.md"));
        assert_eq!(config.extra_entries[1].source(), base.join("docs").canonicalize().unwrap());
        assert_eq!(config.extra_entries[1].target(), Path::new("out/docs"));
    }

    #[test]
    fn missing_resourcepack_is_ignored() {
        let tmp = tempdir().unwrap();
        let config = Config::parse("resourcepack: nope\naccepted_entries: []", tmp.path()).unwrap();
        assert!(config.resourcepack.is_none());
    }
}
