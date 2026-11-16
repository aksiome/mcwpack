use std::collections::HashMap;
use std::fs::File;
use std::io::Cursor;
use std::path::Path;

use anyhow::Result;
use fastanvil::Region as Chunks;
use fastnbt::Value;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::config::Config;

pub struct Region {
    pub chunks: Chunks<File>,
}

/// The parts of a chunk (from `region/`, `entities/` or `poi/`) needed to
/// tell whether it is empty. Chunks are never re-serialized from this struct:
/// kept chunks are written back from their original bytes.
#[derive(Deserialize)]
struct Chunk {
    #[serde(rename = "Status")]
    status: Option<String>,
    /// poi files
    #[serde(rename = "Sections")]
    poi: Option<HashMap<String, IgnoredAny>>,
    /// entities files
    #[serde(rename = "Entities")]
    entities: Option<Vec<IgnoredAny>>,
    sections: Option<Vec<Section>>,
    block_entities: Option<Vec<IgnoredAny>>,
}

#[derive(Deserialize)]
struct Section {
    block_states: Option<BlockStates>,
}

#[derive(Deserialize)]
struct BlockStates {
    #[serde(default)]
    palette: Vec<Value>,
}

/// Block name of a palette entry. Depending on the version an entry is either:
/// - `{Name: "minecraft:stone", Properties: {..}}` (before 26.1)
/// - `"minecraft:stone"` (26.1+, block in its default state)
/// - `{id: "minecraft:stone", properties: {..}}` (26.1+)
/// - `{"": "minecraft:stone"}` (26.1+, string wrapped in a list mixing strings and compounds)
fn block_name(entry: &Value) -> Option<&str> {
    match entry {
        Value::String(name) => Some(name),
        Value::Compound(map) => ["Name", "id", ""].iter().find_map(|key| match map.get(*key) {
            Some(Value::String(name)) => Some(name.as_str()),
            _ => None,
        }),
        _ => None,
    }
}

impl Chunk {
    fn is_empty(&self, ignored_blocks: &[String]) -> bool {
        // chunks that are not fully generated are always discarded
        if self.status.as_ref().is_some_and(|s| s != "full" && s != "minecraft:full") {
            return true;
        }

        let has_items = |list: &Option<Vec<IgnoredAny>>| list.as_ref().is_some_and(|l| !l.is_empty());
        let has_blocks = self.sections.iter().flatten()
            .filter_map(|section| section.block_states.as_ref())
            .flat_map(|states| &states.palette)
            // unknown palette entries are considered as blocks
            .any(|entry| block_name(entry).is_none_or(|name| !ignored_blocks.iter().any(|b| b == name)));

        !(has_blocks
            || has_items(&self.block_entities)
            || has_items(&self.entities)
            || self.poi.as_ref().is_some_and(|poi| !poi.is_empty()))
    }
}

impl Region {
    pub fn load(from: &Path) -> Result<Self> {
        let chunks = Chunks::from_stream(File::open(from)?)?;

        Ok(Self { chunks })
    }

    /// Rebuild the region without its empty chunks. Kept chunks are copied as is,
    /// and chunks that cannot be understood are kept.
    pub fn optimize_bytes(&mut self, config: &Config) -> Result<Vec<u8>> {
        let mut chunks = Chunks::create(Cursor::new(vec![]))?;
        for data in self.chunks.iter() {
            let data = data?;
            let empty = fastnbt::from_bytes::<Chunk>(&data.data)
                .is_ok_and(|chunk| chunk.is_empty(&config.ignored_blocks));
            if !empty {
                chunks.write_chunk(data.x, data.z, &data.data)?;
            }
        }

        Ok(chunks.into_inner()?.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use fastnbt::{Value, nbt};

    use super::*;

    fn chunk(value: Value) -> Chunk {
        // go through bytes like real files
        fastnbt::from_bytes(&fastnbt::to_bytes(&value).unwrap()).unwrap()
    }

    fn with_palette(palette: Value) -> Chunk {
        chunk(nbt!({"Status": "minecraft:full", "sections": [{"block_states": {"palette": palette}}]}))
    }

    #[test]
    fn block_name_supports_all_palette_formats() {
        assert_eq!(block_name(&nbt!("minecraft:stone")), Some("minecraft:stone"));
        assert_eq!(block_name(&nbt!({"Name": "minecraft:stone", "Properties": {"a": "b"}})), Some("minecraft:stone"));
        assert_eq!(block_name(&nbt!({"id": "minecraft:stone", "properties": {"a": "b"}})), Some("minecraft:stone"));
        assert_eq!(block_name(&nbt!({"": "minecraft:stone"})), Some("minecraft:stone"));
        assert_eq!(block_name(&nbt!({"unknown": 1})), None);
        assert_eq!(block_name(&nbt!(1)), None);
    }

    #[test]
    fn modern_palettes_are_understood() {
        // 26.1+ plain strings
        assert!(with_palette(nbt!(["minecraft:air"])).is_empty(&air()));
        assert!(!with_palette(nbt!(["minecraft:air", "minecraft:oak_sign"])).is_empty(&air()));
        // 26.1+ mixed list: strings wrapped in compounds next to id/properties entries
        assert!(with_palette(nbt!([{"": "minecraft:air"}])).is_empty(&air()));
        assert!(!with_palette(nbt!([
            {"": "minecraft:air"},
            {"id": "minecraft:oak_fence", "properties": {"east": "true"}},
        ])).is_empty(&air()));
        // unknown entries keep the chunk
        assert!(!with_palette(nbt!([{"unknown": 1}])).is_empty(&air()));
    }

    fn air() -> Vec<String> {
        vec!["minecraft:air".into()]
    }

    #[test]
    fn air_only_chunk_is_empty() {
        let c = chunk(nbt!({"Status": "minecraft:full", "sections": [
            {"block_states": {"palette": [{"Name": "minecraft:air"}]}},
        ]}));
        assert!(c.is_empty(&air()));
    }

    #[test]
    fn chunk_with_blocks_is_not_empty() {
        let c = chunk(nbt!({"Status": "minecraft:full", "sections": [
            {"block_states": {"palette": [{"Name": "minecraft:air"}]}},
            {"block_states": {"palette": [{"Name": "minecraft:air"}, {"Name": "minecraft:stone"}]}},
        ]}));
        assert!(!c.is_empty(&air()));
        assert!(c.is_empty(&["minecraft:air".into(), "minecraft:stone".into()]));
    }

    #[test]
    fn partially_generated_chunk_is_empty() {
        let stone = nbt!([{"block_states": {"palette": [{"Name": "minecraft:stone"}]}}]);
        assert!(chunk(nbt!({"Status": "minecraft:features", "sections": stone.clone()})).is_empty(&air()));
        // legacy unprefixed status
        assert!(!chunk(nbt!({"Status": "full", "sections": stone})).is_empty(&air()));
    }

    #[test]
    fn block_entities_entities_and_poi_keep_chunk() {
        assert!(!chunk(nbt!({"block_entities": [{"id": "minecraft:chest"}]})).is_empty(&air()));
        assert!(!chunk(nbt!({"Entities": [{"id": "minecraft:pig"}]})).is_empty(&air()));
        assert!(!chunk(nbt!({"Sections": {"0": {"Valid": 1i8}}})).is_empty(&air()));
        assert!(chunk(nbt!({"block_entities": [], "Entities": [], "Sections": {}})).is_empty(&air()));
    }

    #[test]
    fn optimize_drops_empty_chunks_and_keeps_data() {
        use crate::test_support::PathExt;
        let tmp = crate::test_support::tempdir().unwrap();
        let mut region = Chunks::create(Cursor::new(vec![])).unwrap();
        let full = fastnbt::to_bytes(&nbt!({"Status": "minecraft:full", "custom": 42, "sections": [{
            "block_states": {
                "palette": [{"": "minecraft:air"}, {"id": "minecraft:oak_fence", "properties": {"east": "true"}}],
                "data": Value::LongArray(fastnbt::LongArray::new(vec![1, 2, 3])),
            },
        }]})).unwrap();
        let empty = fastnbt::to_bytes(&nbt!({"Status": "minecraft:full", "sections": []})).unwrap();
        let broken = b"not nbt".to_vec();
        region.write_chunk(3, 4, &full).unwrap();
        region.write_chunk(5, 6, &empty).unwrap();
        region.write_chunk(7, 8, &broken).unwrap();
        let path = tmp.path().file("r.0.0.mca", &region.into_inner().unwrap().into_inner());

        let config = crate::Config::parse("accepted_entries: []", tmp.path()).unwrap();
        let bytes = Region::load(&path).unwrap().optimize_bytes(&config).unwrap();

        let mut out = Chunks::from_stream(Cursor::new(bytes)).unwrap();
        let chunks: Vec<_> = out.iter().map(|c| c.unwrap()).collect();
        let coords: Vec<_> = chunks.iter().map(|c| (c.x, c.z)).collect();
        // the empty chunk is dropped, unreadable chunks are kept
        assert_eq!(coords, [(3, 4), (7, 8)]);
        // kept chunks are byte for byte identical
        assert_eq!(chunks[0].data, full);
        assert_eq!(chunks[1].data, broken);
    }
}
