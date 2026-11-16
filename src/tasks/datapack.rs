use super::*;
use crate::output::zip_dir;

impl<O: Output> Packager<O> {
    pub(super) fn package_datapack(&self, path: &WorldPath) -> Result<()> {
        let to = self.output(&path.rel);

        if path.src.is_file() {
            return self.output.copy(&path.src, &to);
        }

        match self.config.zip_datapacks {
            true => self.output.write(&to.with_extension("zip"), &zip_dir(&path.src)?),
            false => self.output.copy_dir_recursive(&path.src, &to),
        }
    }
}
