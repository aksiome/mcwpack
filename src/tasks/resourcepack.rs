use super::*;
use crate::output::zip_dir;

impl<O: Output> Packager<O> {
    pub(super) fn package_resourcepack(&self, path: &Path) -> Result<()> {
        // Since 26.1 the world resource pack lives in resourcepacks/resources.zip
        let to = self.output(Path::new(match self.modern_layout {
            true => "resourcepacks/resources.zip",
            false => "resources.zip",
        }));

        match path.is_file() {
            true => self.output.copy(path, &to),
            false => self.output.write(&to, &zip_dir(path)?),
        }
    }
}
