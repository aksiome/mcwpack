use super::*;

impl<O: Output> Packager<O> {
    pub(super) fn package_extra(&self, extra: &ExtraEntry) -> Result<()> {
        match extra.source().is_file() {
            true => self.output.copy(extra.source(), &extra.target()),
            false => self.output.copy_dir_recursive(extra.source(), &extra.target()),
        }
    }
}
