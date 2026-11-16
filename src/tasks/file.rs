use super::*;

impl<O: Output> Packager<O> {
    pub(super) fn package_file(&self, path: &WorldPath) -> Result<()> {
        self.output.copy(&path.src, &self.output(&path.rel))
    }
}
