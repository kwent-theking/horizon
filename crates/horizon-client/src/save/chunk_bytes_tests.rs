//! The bytes written straight are those of the whole tree, `Record::tag`, which is how every
//! chunk was saved before.
use super::super::{
    compression_pool::{compress_records, holding_selected_codec},
    section_nbt::tests::{test_biomes, test_registry},
};
use super::*;
use horizon_core::paletted::Strategy;

const STATES: u32 = 3000;
const BIOMES: [&str; 5] = ["badlands", "desert", "forest", "plains", "taiga"];
/// Different states in a section: every saved width from one value (no data) to 12 bits.
const DISTINCT: [u32; 13] = [1, 2, 3, 16, 17, 33, 65, 129, 256, 257, 600, 1500, 3000];

struct Random(u64);
impl Random {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 32) % u64::from(bound)) as u32
    }
}

/// Air, a block without properties, and blocks of three states, the first of each its default.
fn registry() -> &'static BlockRegistry {
    static REGISTRY: OnceLock<BlockRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let name = |id: u32| match id {
            0 => "minecraft:air".to_owned(),
            1 => "test:bare".to_owned(),
            _ => format!("test:block_{}", (id - 2) / 3),
        };
        let states = (0..STATES).map(|id| {
            let mut state = vec![("id", string(&name(id)))];
            if id >= 2 {
                let axis = ["x", "y", "z"][(id as usize - 2) % 3];
                let lit = ["true", "false"][id as usize % 2];
                let properties = [("lit", string(lit)), ("axis", string(axis))];
                state.push(("properties", Tag::compound(properties)));
            }
            Tag::compound(state)
        });
        let defaults = (0..STATES)
            .filter(|&id| id < 2 || is_first(id))
            .map(|id| (JavaString::from(name(id).as_str()), Tag::Int(id as i32)));
        BlockRegistry::from_nbt(&Tag::compound([
            ("DataVersion", Tag::Int(horizon_world::DATA_VERSION)),
            ("states", Tag::List(states.collect())),
            ("defaults", Tag::Compound(defaults.collect())),
        ]))
        .unwrap()
    })
}
fn is_first(id: u32) -> bool {
    id >= 2 && (id - 2).is_multiple_of(3)
}

/// The block without properties counts as no default, so that it is saved as a compound.
fn tables() -> Arc<SaveTables> {
    let facts: Vec<_> = (0..STATES)
        .map(|id| (id == 0, false, id % 2 == 1, id % 3 == 1))
        .collect();
    let mut tables = SaveTables::for_heightmaps(crate::assets::Properties::for_tests(&facts));
    tables.default_state = (0..STATES).map(|id| id == 0 || is_first(id)).collect();
    tables.block_names = vec!["minecraft:air".into(), "test:bare".into()];
    Arc::new(tables)
}

fn blocks(random: &mut Random, distinct: u32, only_defaults: bool) -> PalettedContainer {
    let first = random.below(STATES);
    let state = |slot: u32| {
        if only_defaults {
            2 + 3 * slot
        } else {
            // 7 shares no factor with the number of states.
            (first + slot * 7) % STATES
        }
    };
    let values: Vec<u32> = (0..4096)
        .map(|i| match distinct {
            // Long runs, which the warm form packs.
            2 => state((i >> 8) & 1),
            _ if i < distinct => state(i),
            _ => state(random.below(distinct)),
        })
        .collect();
    PalettedContainer::from_values(Strategy::blocks(16), &values)
}

fn biomes(random: &mut Random, kind: usize) -> PalettedContainer {
    // One past the table is saved as plains.
    let mut pick = |_: u32| random.below(BIOMES.len() as u32 + 1);
    match kind {
        0 => PalettedContainer::new(BIOME_STRATEGY, 2),
        1 => {
            let values: Vec<u32> = (0..64).map(&mut pick).collect();
            PalettedContainer::from_values(BIOME_STRATEGY, &values)
        }
        2 => PalettedContainer::new(BLOCK_BIOME_STRATEGY, 1),
        _ => {
            let values: Vec<u32> = (0..4096).map(&mut pick).collect();
            PalettedContainer::from_values(BLOCK_BIOME_STRATEGY, &values)
        }
    }
}

fn light(random: &mut Random, kind: usize) -> Light {
    let mut layer = |mask: u32, rest: u8| {
        let mut light = [0u8; 4096];
        light.fill_with(|| (random.below(256) & mask) as u8 | rest);
        light
    };
    match kind {
        0 => Light::Uniform(0xF0),
        1 => Light::Uniform(0),
        2 => Light::Uniform(0xF7),
        3 => Light::from_slice(&layer(0xF0, 3)),
        4 => Light::from_slice(&layer(0x0F, 0xF0)),
        _ => Light::from_slice(&layer(0xFF, 0)),
    }
}

fn chunk(seed: u64) -> Chunk {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut chunk = Chunk::empty(seed as i32 - 3, 5);
    chunk.lit = seed % 4 != 3;
    // The sections above keep full sky light, so that some layers are left out.
    let lit_sections = 4 + seed as usize * 3;
    for (si, section) in chunk.sections.iter_mut().enumerate() {
        let at = si + seed as usize;
        let distinct = DISTINCT[at % DISTINCT.len()];
        let section = Arc::make_mut(section);
        let only_defaults = distinct <= 600 && si.is_multiple_of(3);
        section.blocks = blocks(&mut random, distinct, only_defaults);
        section.biomes = biomes(&mut random, at % 4);
        if si < lit_sections {
            section.light = light(&mut random, at % 6);
        }
        if distinct == 2 && si.is_multiple_of(2) {
            assert!(section.blocks.compress_words());
        } else if si % 4 == 1 {
            // Leaves a palette entry no block uses.
            let old = section.blocks.set(9, 1);
            section.blocks.set(9, old);
        }
    }
    if seed % 3 != 2 {
        add_extras(&mut chunk, &mut random);
    }
    chunk
}

/// Block entities modelled and not, ticks, structures, blending data and other kept root keys on
/// both sides of `sections`, one of them with `sections` of its own.
fn add_extras(chunk: &mut Chunk, random: &mut Random) {
    let entity = |id: &str, x: i32| {
        Tag::compound([
            ("id", string(id)),
            ("x", Tag::Int(chunk.x * 16 + x)),
            ("y", Tag::Int(40)),
            ("z", Tag::Int(chunk.z * 16)),
            (
                "Items",
                Tag::List(vec![Tag::compound([
                    ("Slot", Tag::Byte(3)),
                    ("id", string("minecraft:stone")),
                    ("count", Tag::Int(x + 1)),
                ])]),
            ),
        ])
    };
    let chest = |x| decode_block_entity(&entity("minecraft:chest", x)).unwrap();
    let chests = [2, 1, 7].map(chest);
    let inner = Tag::compound([
        ("sections", Tag::List(vec![Tag::Int(1), string("two")])),
        ("weight", Tag::Double(f64::NAN.to_bits())),
    ]);
    let structures = Tag::compound([
        ("References", Tag::Compound(Compound::new())),
        ("starts", Tag::compound([("test:tower", inner.clone())])),
    ]);
    let blending = [("min_section", Tag::Int(-4)), ("max_section", Tag::Int(20))];
    let mut extras = crate::chunk::ChunkExtras {
        block_entities: vec![entity("test:unknown", 9)],
        last_update: 1234,
        ..Default::default()
    };
    extras.root = [
        ("blending_data", Tag::compound(blending)),
        ("aaa", inner.clone()),
        ("sections", Tag::List(vec![Tag::Int(4)])),
        ("sections2", inner),
        ("structures", structures),
        ("zz\u{e9}", string("\0kept\u{1F600}")),
    ]
    .into_iter()
    .map(|(key, value)| (key.into(), value))
    .collect();
    for i in 0..12 {
        let tick = SavedTick {
            kind: TickTypeId(i % 4),
            pos: BlockPos::new(random.below(16) as i32, 60, 3),
            delay: i as i32 - 2,
            priority: TickPriority::default(),
        };
        extras.block_ticks.push(tick);
        extras.fluid_ticks.push(tick);
    }
    chunk.block_entities.extend(chests);
    chunk.saved = Some(Arc::new(extras));
    chunk.structure_refs = vec![
        ("test:tower".into(), (3, -4)),
        ("test:hut".into(), (-1, 2)),
        ("test:tower".into(), (0, 9)),
    ];
}

fn encoding(tables: Option<Arc<SaveTables>>, shape: LevelShape) -> Encoding {
    Encoding {
        registry: registry(),
        biomes: test_biomes(&BIOMES),
        tables,
        shape,
        section_palettes: None,
        block_entities: None,
        provenance: false,
    }
}

fn direct(record: &Record) -> Option<Vec<u8>> {
    let Record::Chunk(chunk, encoding, blending) = record else {
        panic!("a chunk record");
    };
    let root = root_without_sections(chunk, encoding, blending.as_deref());
    root_bytes(&root, chunk, encoding, Limits::saved())
}
fn whole(record: &Record) -> Vec<u8> {
    nbt::write_named(&record.tag().unwrap(), Limits::saved()).unwrap()
}

#[test]
fn chunks_written_straight_are_the_bytes_of_the_tree() {
    let mut heights = [f32::MAX; 16];
    heights[12] = 70.0;
    let blending = Arc::new(BlendingData::unpack(-4, 20, Some(&heights)).unwrap());
    let level = |min_y, height, sky_light| LevelShape {
        min_y,
        height,
        sky_light,
        ..LevelShape::OVERWORLD
    };
    let encodings = [
        encoding(Some(tables()), LevelShape::OVERWORLD),
        encoding(None, LevelShape::OVERWORLD),
        Encoding {
            section_palettes: Some(section_nbt::new_budget()),
            block_entities: Some(Arc::new(BlockEntityCache::default())),
            ..encoding(Some(tables()), LevelShape::OVERWORLD)
        },
        Encoding {
            provenance: true,
            ..encoding(Some(tables()), LevelShape::OVERWORLD)
        },
        // Without sky light, with sections outside the level, and with only those.
        encoding(None, level(-64, 384, false)),
        encoding(None, level(0, 128, true)),
        encoding(None, level(1024, 16, true)),
    ]
    .map(Arc::new);
    let mut widths = std::collections::BTreeSet::new();
    for seed in 0..8u64 {
        let chunk = Arc::new(chunk(seed));
        widths.extend(chunk.sections.iter().map(|s| s.blocks.pack().bits));
        for (i, encoding) in encodings.iter().enumerate() {
            let blending = seed.is_multiple_of(2).then(|| Arc::clone(&blending));
            let record = Record::Chunk(Arc::clone(&chunk), Arc::clone(encoding), blending);
            // A repeated save reads the palettes the ones before it kept.
            for save in 0..3 {
                let bytes = direct(&record).expect("written straight");
                assert!(
                    bytes == whole(&record),
                    "seed {seed}, encoding {i}, save {save}"
                );
            }
        }
    }
    assert!(widths.into_iter().eq([0, 4, 5, 6, 7, 8, 9, 10, 11, 12]));
    let stats = encodings[2].section_palettes.as_ref().unwrap().stats();
    assert!(stats.hits > 0 && stats.resident > 0 && stats.packs > 0);
}

#[test]
fn block_palettes_mix_names_and_compounds_as_the_tree_does() {
    let encoding = encoding(Some(tables()), LevelShape::OVERWORLD);
    let element = |ids: &[u32]| {
        let mut bytes = Vec::new();
        assert!(write_block_palette(ids, &encoding, &mut bytes));
        bytes[0]
    };
    // Names alone, states alone, both, and a state the registry lacks.
    assert_eq!(element(&[0, 2, 5]), STRING);
    assert_eq!(element(&[1, 3, 4]), COMPOUND);
    assert_eq!(element(&[0, 3]), COMPOUND);
    assert_eq!(element(&[0, STATES + 5]), STRING);

    let encoding = Arc::new(self::encoding(None, LevelShape::OVERWORLD));
    let mut chunk = Chunk::empty(0, 0);
    let blocks = &mut Arc::make_mut(&mut chunk.sections[0]).blocks;
    *blocks = PalettedContainer::new(Strategy::blocks(16), 3);
    blocks.set(1, STATES + 5);
    blocks.set(2, 1);
    let record = Record::Chunk(Arc::new(chunk), encoding, None);
    assert_eq!(direct(&record), Some(whole(&record)));
}

#[test]
fn a_name_that_is_not_ascii_leaves_the_chunk_to_the_tree() {
    let long = "x".repeat(70_000);
    for name in ["test:\u{e9}", "test:\0", long.as_str()] {
        let registry = Box::leak(Box::new(test_registry(&["minecraft:air", name], false)));
        let mut chunk = Chunk::empty(0, 0);
        let section = Arc::make_mut(&mut chunk.sections[3]);
        section.blocks = PalettedContainer::new(Strategy::blocks(16), 1);
        let encoding = Encoding {
            registry,
            ..encoding(None, LevelShape::OVERWORLD)
        };
        let record = Record::Chunk(Arc::new(chunk), Arc::new(encoding), None);
        assert!(direct(&record).is_none());
        let saved = record.compressed(Compression::None, 1).unwrap().unwrap();
        assert!(saved.compressed == whole(&record));
    }
}

#[test]
fn compressed_chunk_records_are_the_ones_made_from_the_tree() {
    let encoding = Arc::new(encoding(Some(tables()), LevelShape::OVERWORLD));
    let records: Vec<_> = (0..6)
        .map(|seed| Record::Chunk(Arc::new(chunk(seed)), Arc::clone(&encoding), None))
        .collect();
    let keyed: Vec<_> = records.iter().map(|r| ((0, 0), r)).collect();
    let _codec = holding_selected_codec();
    let compression = Compression::selected();
    for (record, got) in records.iter().zip(compress_records(&keyed, 77)) {
        let got = got.unwrap().unwrap();
        let tag = record.tag().unwrap();
        let expected = ChunkRecord::from_nbt(&tag, compression, 77, Limits::saved()).unwrap();
        assert_eq!(got.compression, expected.compression);
        assert_eq!(got.timestamp, expected.timestamp);
        assert!(got.compressed == expected.compressed);
    }
}
