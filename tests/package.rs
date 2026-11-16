//! End to end packaging of synthetic worlds (26.1+ and legacy layouts).

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use fastnbt::{IntArray, Value};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use mcwpack::{Config, DirOutput, Packager, ZipOutput};
use tempfile::tempdir;

fn compound(entries: Vec<(&str, Value)>) -> Value {
    Value::Compound(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn write_gz_nbt(path: &Path, value: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = GzEncoder::new(vec![], Compression::fast());
    encoder.write_all(&fastnbt::to_bytes(value).unwrap()).unwrap();
    fs::write(path, encoder.finish().unwrap()).unwrap();
}

fn read_gz_nbt(path: &Path) -> HashMap<String, Value> {
    let mut bytes = vec![];
    GzDecoder::new(fs::File::open(path).unwrap()).read_to_end(&mut bytes).unwrap();
    fastnbt::from_bytes(&bytes).unwrap()
}

fn chunk(block: &str) -> Vec<u8> {
    fastnbt::to_bytes(&compound(vec![
        ("Status", Value::String("minecraft:full".into())),
        ("sections", Value::List(vec![compound(vec![
            ("block_states", compound(vec![
                ("palette", Value::List(vec![compound(vec![
                    ("Name", Value::String(block.into())),
                ])])),
            ])),
        ])])),
    ])).unwrap()
}

/// Chunk using the 26.1+ palette format (plain block name strings).
fn modern_chunk(blocks: &[&str]) -> Vec<u8> {
    fastnbt::to_bytes(&compound(vec![
        ("Status", Value::String("minecraft:full".into())),
        ("sections", Value::List(vec![compound(vec![
            ("block_states", compound(vec![
                ("palette", Value::List(blocks.iter().map(|b| Value::String((*b).into())).collect())),
            ])),
        ])])),
    ])).unwrap()
}

/// Region with a legacy stone chunk, a modern stone chunk and two empty chunks.
fn write_region(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut region = fastanvil::Region::create(Cursor::new(vec![])).unwrap();
    region.write_chunk(0, 0, &chunk("minecraft:stone")).unwrap();
    region.write_chunk(1, 0, &chunk("minecraft:air")).unwrap();
    region.write_chunk(2, 0, &modern_chunk(&["minecraft:air", "minecraft:stone"])).unwrap();
    region.write_chunk(3, 0, &modern_chunk(&["minecraft:air"])).unwrap();
    fs::write(path, region.into_inner().unwrap().into_inner()).unwrap();
}

fn make_world(root: &Path) {
    write_gz_nbt(&root.join("level.dat"), &compound(vec![("Data", compound(vec![
        ("LevelName", Value::String("Old name".into())),
        ("DataVersion", Value::Int(4700)),
        ("singleplayer_uuid", Value::IntArray(IntArray::new(vec![1, 2, 3, 4]))),
        ("DataPacks", compound(vec![
            ("Enabled", Value::List(vec![
                Value::String("vanilla".into()),
                Value::String("file/mypack".into()),
            ])),
            ("Disabled", Value::List(vec![])),
        ])),
    ]))]));

    write_gz_nbt(&root.join("data/minecraft/scoreboard.dat"), &compound(vec![
        ("DataVersion", Value::Int(4700)),
        ("data", compound(vec![
            ("PlayerScores", Value::List(vec![
                compound(vec![("Name", Value::String("keep".into())), ("Score", Value::Int(1))]),
                compound(vec![("Name", Value::String("drop".into())), ("Score", Value::Int(2))]),
            ])),
            ("Objectives", Value::List(vec![])),
            ("Teams", Value::List(vec![])),
        ])),
    ]));
    write_gz_nbt(&root.join("data/minecraft/maps/1.dat"), &compound(vec![]));
    write_gz_nbt(&root.join("data/minecraft/game_rules.dat"), &compound(vec![]));
    write_gz_nbt(&root.join("dimensions/minecraft/overworld/data/minecraft/raids.dat"), &compound(vec![]));
    write_gz_nbt(&root.join("players/data/00000001-0000-0002-0000-000300000004.dat"), &compound(vec![]));

    write_region(&root.join("dimensions/minecraft/overworld/region/r.0.0.mca"));
    write_region(&root.join("dimensions/minecraft/the_nether/region/r.0.0.mca"));

    let pack = root.join("datapacks/mypack");
    fs::create_dir_all(pack.join("data")).unwrap();
    fs::write(pack.join("pack.mcmeta"), r#"{"pack":{"pack_format":99}}"#).unwrap();
}

#[test]
fn packages_modern_world() {
    let tmp = tempdir().unwrap();
    let base = tmp.path();
    let world = base.join("world");
    let out = base.join("out");
    let rp = base.join("rp");
    make_world(&world);
    fs::create_dir_all(&rp).unwrap();
    fs::write(rp.join("pack.mcmeta"), "{}").unwrap();

    let yaml = Config::DEFAULT
        .replace("\nname: null", "\nname: New name")
        .replace("resourcepack: null", &format!("resourcepack: '{}'", rp.display()))
        .replace("# accepted_scores:", "accepted_scores: [keep]");
    let config = Config::parse(&yaml, base).unwrap();

    Packager::new(config, world.clone(), DirOutput::new(&out)).run().unwrap();

    let exists = |p: &str| out.join(p).exists();
    assert!(exists("level.dat"));
    assert!(exists("data/minecraft/scoreboard.dat"));
    assert!(exists("data/minecraft/maps/1.dat"));
    assert!(exists("data/minecraft/game_rules.dat"));
    assert!(exists("dimensions/minecraft/overworld/data/minecraft/raids.dat"));
    assert!(exists("dimensions/minecraft/overworld/region/r.0.0.mca"));
    assert!(exists("datapacks/mypack.zip"));
    assert!(exists("resourcepacks/resources.zip"));
    assert!(!exists("resources.zip"));
    assert!(!exists("players"));
    assert!(!exists("dimensions/minecraft/the_nether"));

    let level = read_gz_nbt(&out.join("level.dat"));
    let Value::Compound(data) = &level["Data"] else { panic!() };
    assert_eq!(data["LevelName"], Value::String("New name".into()));
    assert!(!data.contains_key("singleplayer_uuid"));
    assert!(!data.contains_key("Player"));
    let Value::Compound(packs) = &data["DataPacks"] else { panic!() };
    assert_eq!(packs["Enabled"], Value::List(vec![
        Value::String("vanilla".into()),
        Value::String("file/mypack.zip".into()),
    ]));

    let scoreboard = read_gz_nbt(&out.join("data/minecraft/scoreboard.dat"));
    let Value::Compound(sb) = &scoreboard["data"] else { panic!() };
    let Value::List(scores) = &sb["PlayerScores"] else { panic!() };
    assert_eq!(scores.len(), 1);

    // air-only chunks (legacy and 26.1+ palettes) are removed, the others are kept unchanged
    let file = fs::File::open(out.join("dimensions/minecraft/overworld/region/r.0.0.mca")).unwrap();
    let mut region = fastanvil::Region::from_stream(file).unwrap();
    let kept: Vec<_> = region.iter().map(|c| c.unwrap()).collect();
    assert_eq!(kept.iter().map(|c| (c.x, c.z)).collect::<Vec<_>>(), [(0, 0), (2, 0)]);
    // (compared as NBT: the helpers build maps, so key order varies between calls)
    let nbt = |bytes: &[u8]| fastnbt::from_bytes::<Value>(bytes).unwrap();
    assert_eq!(nbt(&kept[0].data), nbt(&chunk("minecraft:stone")));
    assert_eq!(nbt(&kept[1].data), nbt(&modern_chunk(&["minecraft:air", "minecraft:stone"])));

}

#[test]
fn packages_legacy_world_to_zip() {
    let tmp = tempdir().unwrap();
    let base = tmp.path();
    let world = base.join("world");
    write_gz_nbt(&world.join("level.dat"), &compound(vec![("Data", compound(vec![
        ("LevelName", Value::String("Legacy".into())),
        ("Player", compound(vec![("Health", Value::Float(20.0))])),
        ("DataPacks", compound(vec![
            ("Enabled", Value::List(vec![Value::String("file/mypack".into())])),
            ("Disabled", Value::List(vec![])),
        ])),
    ]))]));
    write_gz_nbt(&world.join("data/scoreboard.dat"), &compound(vec![
        ("DataVersion", Value::Int(3700)),
        ("data", compound(vec![
            ("PlayerScores", Value::List(vec![])),
            ("Objectives", Value::List(vec![])),
        ])),
    ]));
    write_region(&world.join("region/r.0.0.mca"));
    write_region(&world.join("DIM-1/region/r.0.0.mca"));
    let pack = world.join("datapacks/mypack/data/ns/function");
    fs::create_dir_all(&pack).unwrap();
    fs::write(pack.join("load.mcfunction"), "say hi").unwrap();
    fs::write(world.join("datapacks/mypack/pack.mcmeta"), "{}").unwrap();
    let rp = base.join("rp");
    fs::create_dir_all(&rp).unwrap();
    fs::write(rp.join("pack.mcmeta"), "{}").unwrap();
    fs::write(base.join("Readme.md"), "readme").unwrap();
    let docs = base.join("docs/sub");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("a.txt"), "a").unwrap();

    // relative paths are resolved against the config directory
    let yaml = Config::DEFAULT
        .replace("resourcepack: null", "resourcepack: rp")
        .replace("zip_datapacks: true", "zip_datapacks: false")
        .replace("dirname: null", "dirname: Legacy")
        .replace("# extra_entries:", "extra_entries:
  - Readme.md
  - source: docs
    target: extra/docs
#");
    let config = Config::parse(&yaml, base).unwrap();
    assert_eq!(config.extra_entries.len(), 2);

    let out = base.join("out.zip");
    Packager::new(config, world.clone(), ZipOutput::create(&out).unwrap()).run().unwrap();

    let mut zip = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
    let mut names: Vec<_> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert_eq!(names, vec![
        "Legacy/data/scoreboard.dat",
        "Legacy/datapacks/mypack/data/ns/function/load.mcfunction",
        "Legacy/datapacks/mypack/pack.mcmeta",
        "Legacy/level.dat",
        "Legacy/region/r.0.0.mca",
        "Legacy/resources.zip",
        "Readme.md",
        "extra/docs/sub/a.txt",
    ]);

    let mut bytes = vec![];
    zip.by_name("Legacy/level.dat").unwrap().read_to_end(&mut bytes).unwrap();
    let mut nbt = vec![];
    GzDecoder::new(&bytes[..]).read_to_end(&mut nbt).unwrap();
    let level: HashMap<String, Value> = fastnbt::from_bytes(&nbt).unwrap();
    let Value::Compound(data) = &level["Data"] else { panic!() };
    assert_eq!(data["Player"], Value::Compound(HashMap::new()));
    let Value::Compound(packs) = &data["DataPacks"] else { panic!() };
    assert_eq!(packs["Enabled"], Value::List(vec![Value::String("file/mypack".into())]));

}

fn empty_world(base: &Path) -> std::path::PathBuf {
    let world = base.join("world");
    write_gz_nbt(&world.join("level.dat"), &compound(vec![("Data", compound(vec![
        ("LevelName", Value::String("w".into())),
        ("DataPacks", compound(vec![
            ("Enabled", Value::List(vec![])),
            ("Disabled", Value::List(vec![])),
        ])),
    ]))]));
    fs::create_dir_all(world.join("dimensions")).unwrap();
    world
}

#[test]
fn region_cleaning() {
    let tmp = tempdir().unwrap();
    let base = tmp.path();
    let world = empty_world(base);
    let region_dir = world.join("dimensions/minecraft/overworld/region");

    // a region holding only an air chunk
    let mut region = fastanvil::Region::create(Cursor::new(vec![])).unwrap();
    region.write_chunk(0, 0, &chunk("minecraft:air")).unwrap();
    fs::create_dir_all(&region_dir).unwrap();
    fs::write(region_dir.join("r.1.1.mca"), region.into_inner().unwrap().into_inner()).unwrap();
    // a header-only region
    fs::write(region_dir.join("r.2.2.mca"), vec![0u8; 8192]).unwrap();
    // a region with content
    write_region(&region_dir.join("r.0.0.mca"));

    let run = |yaml: String, out: &Path| {
        let config = Config::parse(&yaml, base).unwrap();
        Packager::new(config, world.clone(), DirOutput::new(out)).run().unwrap();
    };
    let out_region = |out: &Path, name: &str| out.join("dimensions/minecraft/overworld/region").join(name);

    let cleaned = base.join("cleaned");
    run(Config::DEFAULT.to_owned(), &cleaned);
    assert!(out_region(&cleaned, "r.0.0.mca").exists());
    assert!(!out_region(&cleaned, "r.1.1.mca").exists(), "air only region should be dropped");
    assert!(!out_region(&cleaned, "r.2.2.mca").exists(), "header only region should be dropped");

    let raw = base.join("raw");
    run(Config::DEFAULT.replace("clean_chunks: true", "clean_chunks: false"), &raw);
    assert_eq!(
        fs::read(out_region(&raw, "r.1.1.mca")).unwrap(),
        fs::read(region_dir.join("r.1.1.mca")).unwrap(),
        "regions are copied as is without clean_chunks",
    );
    assert!(!out_region(&raw, "r.2.2.mca").exists(), "header only region is always dropped");

}

#[test]
fn scoreboard_filtering() {
    let tmp = tempdir().unwrap();
    let base = tmp.path();
    let world = empty_world(base);
    let named = |name: &str| compound(vec![("Name", Value::String(name.into()))]);
    write_gz_nbt(&world.join("data/minecraft/scoreboard.dat"), &compound(vec![
        ("DataVersion", Value::Int(4700)),
        ("data", compound(vec![
            ("PlayerScores", Value::List(vec![named("#global"), named("Steve"), named("#tmp")])),
            ("Objectives", Value::List(vec![named("game.state"), named("debug"), named("game.timer")])),
            ("Teams", Value::List(vec![named("red")])),
        ])),
    ]));

    let yaml = Config::DEFAULT
        .replace("# accepted_scores:", "accepted_scores: ['#global']")
        .replace("# accepted_objectives:", "accepted_objectives: ['game.*']");
    let out = base.join("out");
    Packager::new(Config::parse(&yaml, base).unwrap(), world, DirOutput::new(&out)).run().unwrap();

    let nbt = read_gz_nbt(&out.join("data/minecraft/scoreboard.dat"));
    let Value::Compound(data) = &nbt["data"] else { panic!() };
    assert_eq!(data["PlayerScores"], Value::List(vec![named("#global")]));
    assert_eq!(data["Objectives"], Value::List(vec![named("game.state"), named("game.timer")]));
    // untouched fields are kept
    assert_eq!(data["Teams"], Value::List(vec![named("red")]));
    assert_eq!(nbt["DataVersion"], Value::Int(4700));

}
