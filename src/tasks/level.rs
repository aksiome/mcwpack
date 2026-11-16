use super::*;
use crate::minecraft::{Level, NbtFormat};

impl<O: Output> Packager<O> {
    pub(super) fn package_level(&self, path: &WorldPath) -> Result<()> {
        let mut nbt = Level::load(&path.src)?;

        if let Some(name) = &self.config.name {
            nbt.data.name = name.to_owned();
        }
        if self.config.reset_player {
            nbt.reset_player();
        }
        if self.config.zip_datapacks {
            nbt.walk_datapacks(|value| {
                if value.starts_with("file/") && !value.ends_with(".zip") {
                    value.push_str(".zip");
                }
            });
        }

        self.output.write(&self.output(&path.rel), &nbt.to_bytes()?)
    }
}
