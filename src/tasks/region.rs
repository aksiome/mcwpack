use anyhow::Context;

use super::*;
use crate::minecraft::Region;

/// A region file is made of an 8KiB header followed by chunk sectors.
const REGION_HEADER_SIZE: usize = 8192;

impl<O: Output> Packager<O> {
    pub(super) fn package_region(&self, path: &WorldPath) -> Result<()> {
        if path.src.metadata()?.len() <= REGION_HEADER_SIZE as u64 {
            self.skip_region(path);
            return Ok(());
        }

        let to = self.output(&path.rel);

        if !self.config.clean_chunks {
            return self.output.copy(&path.src, &to);
        }

        let contents = Region::load(&path.src)
            .context("could not read region")?
            .optimize_bytes(&self.config)
            .context("could not process region")?;

        if contents.len() <= REGION_HEADER_SIZE {
            self.skip_region(path);
            return Ok(());
        }

        self.output.write(&to, &contents)
    }

    fn skip_region(&self, path: &WorldPath) {
        self.progress.suspend(|| log::info!("skipped empty region [{}]", path.rel.display()));
    }
}
