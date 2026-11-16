//! Prepare a Minecraft Java world for release: filter files, remove empty
//! chunks, zip datapacks, filter scoreboards and add extra files.
//!
//! ```no_run
//! use mcwpack::{Config, Packager, ZipOutput};
//! # fn main() -> anyhow::Result<()> {
//! let config = Config::parse(Config::DEFAULT, std::path::Path::new("."))?;
//! let output = ZipOutput::create("my-map.zip".as_ref())?;
//! Packager::new(config, "saves/my-map".into(), output).run()?;
//! # Ok(())
//! # }
//! ```

mod config;
mod minecraft;
mod output;
mod packager;
mod tasks;
#[cfg(test)]
mod test_support;

pub use config::{Config, ExtraEntry};
pub use output::{DirOutput, Output, ZipOutput};
pub use packager::Packager;
