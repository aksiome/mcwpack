use serde::{Deserialize, Serialize};

use super::nbt::{NbtFormat, Compound};

impl NbtFormat for Level {}

#[derive(Serialize, Deserialize)]
pub struct Level {
    #[serde(rename = "Data")]
    pub data: Data,
}

#[derive(Serialize, Deserialize)]
pub struct Data {
    #[serde(rename = "LevelName")]
    pub name: String,
    #[serde(rename = "DataPacks")]
    pub datapacks: DataPacks,
    #[serde(flatten)]
    other: Compound,
}

#[derive(Serialize, Deserialize)]
pub struct DataPacks {
    #[serde(rename = "Enabled")]
    pub enabled: Vec<String>,
    #[serde(rename = "Disabled")]
    pub disabled: Vec<String>,
}

impl Level {
    /// Reset the singleplayer data.
    /// Before 26.1 the player is stored inline in `Player`, since 26.1 the
    /// level only references `players/data/<uuid>.dat` via `singleplayer_uuid`.
    pub fn reset_player(&mut self) {
        if let Some(fastnbt::Value::Compound(player)) = self.data.other.get_mut("Player") {
            player.clear();
        }
        self.data.other.remove("singleplayer_uuid");
    }

    pub fn walk_datapacks(&mut self, callback: fn(&mut String)) {
        self.walk_enabled_datapacks(callback);
        self.walk_disabled_datapacks(callback);
    }

    pub fn walk_disabled_datapacks(&mut self, callback: fn(&mut String)) {
        for datapack in self.data.datapacks.disabled.iter_mut() {
            callback(datapack);
        }
    }

    pub fn walk_enabled_datapacks(&mut self, callback: fn(&mut String)) {
        for datapack in self.data.datapacks.enabled.iter_mut() {
            callback(datapack);
        }
    }
}

#[cfg(test)]
mod tests {
    use fastnbt::{IntArray, Value, nbt};

    use super::*;

    fn level(extra: Value) -> Level {
        let Value::Compound(mut data) = nbt!({
            "LevelName": "world",
            "DataPacks": {"Enabled": ["vanilla", "file/a", "file/b.zip"], "Disabled": ["file/c"]},
        }) else { unreachable!() };
        let Value::Compound(extra) = extra else { unreachable!() };
        data.extend(extra);
        // go through bytes like real files (fastnbt::from_value hangs on arrays in flattened maps)
        let bytes = fastnbt::to_bytes(&nbt!({"Data": Value::Compound(data)})).unwrap();
        fastnbt::from_bytes(&bytes).unwrap()
    }

    #[test]
    fn reset_player_clears_legacy_player() {
        let mut level = level(nbt!({"Player": {"Health": 20.0f32}}));
        level.reset_player();
        assert_eq!(level.data.other["Player"], Value::Compound(Default::default()));
    }

    #[test]
    fn reset_player_removes_singleplayer_uuid() {
        let mut level = level(nbt!({"singleplayer_uuid": Value::IntArray(IntArray::new(vec![1, 2, 3, 4]))}));
        level.reset_player();
        assert!(!level.data.other.contains_key("singleplayer_uuid"));
        assert!(!level.data.other.contains_key("Player"));
    }

    #[test]
    fn walk_datapacks_visits_enabled_and_disabled() {
        let mut level = level(nbt!({}));
        level.walk_datapacks(|v| v.push('!'));
        assert_eq!(level.data.datapacks.enabled, ["vanilla!", "file/a!", "file/b.zip!"]);
        assert_eq!(level.data.datapacks.disabled, ["file/c!"]);
    }

    #[test]
    fn unknown_fields_survive_roundtrip() {
        let level = level(nbt!({"version_history": ["26.3"], "spawn": {"pos": [1, 2, 3]}}));
        let bytes = level.to_bytes().unwrap();
        let mut nbt = vec![];
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut nbt).unwrap();
        let back: Level = fastnbt::from_bytes(&nbt).unwrap();
        assert_eq!(back.data.other["version_history"], level.data.other["version_history"]);
        assert_eq!(back.data.other["spawn"], level.data.other["spawn"]);
    }
}
