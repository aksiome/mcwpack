use super::*;
use crate::minecraft::{NbtFormat, Scoreboard};

impl<O: Output> Packager<O> {
    pub(super) fn package_scoreboard(&self, path: &WorldPath) -> Result<()> {
        let mut nbt = Scoreboard::load(&path.src)?;

        if !self.config.accepted_scores.is_empty() {
            nbt.data.scores.retain(|e| self.config.accepted_scores.is_match(&e.name));
        }
        if !self.config.accepted_objectives.is_empty() {
            nbt.data.objectives.retain(|e| self.config.accepted_objectives.is_match(&e.name));
        }

        self.output.write(&self.output(&path.rel), &nbt.to_bytes()?)
    }
}
