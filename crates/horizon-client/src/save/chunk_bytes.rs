//! A saved chunk's `sections`, written straight into its NBT bytes: the tree of them, a compound
//! and its key strings for every palette entry and a second copy of every array, was most of what
//! encoding a chunk built. The rest of the chunk is still a tree, and so is a chunk these bytes
//! cannot hold; the bytes are the tree's either way.
use super::*;

// `Tag::id` of the values a section holds.
const BYTE: u8 = 1;
const BYTE_ARRAY: u8 = 7;
const STRING: u8 = 8;
const LIST: u8 = 9;
const COMPOUND: u8 = 10;
const LONG_ARRAY: u8 = 12;

/// Bytes of one light layer.
const LAYER: usize = 2048;
/// About what a section takes besides its palette indices and light.
const SECTION_ROOM: usize = 512;

impl Record {
    /// The record encoded and compressed; `None` for a deletion.
    pub(super) fn compressed(
        &self,
        compression: Compression,
        timestamp: u32,
    ) -> std::io::Result<Option<ChunkRecord>> {
        let limits = Limits::saved();
        let Record::Chunk(chunk, encoding, blending) = self else {
            return self
                .tag()
                .map(|tag| ChunkRecord::from_nbt(&tag, compression, timestamp, limits))
                .transpose();
        };
        let mut root = root_without_sections(chunk, encoding, blending.as_deref());
        if let Some(bytes) = root_bytes(&root, chunk, encoding, limits) {
            drop(root);
            return Ok(Some(ChunkRecord {
                compression,
                compressed: compression.encode(&bytes)?,
                timestamp,
            }));
        }
        let sections = encode_sections(
            chunk,
            encoding.registry,
            &encoding.biomes,
            encoding.tables.as_deref(),
            encoding.shape,
            encoding.section_palettes.as_ref(),
        );
        put(&mut root.tag, "sections", Tag::List(sections));
        ChunkRecord::from_nbt(&root, compression, timestamp, limits).map(Some)
    }
}

/// The chunk's NBT with an empty `sections` list.
fn root_without_sections(
    chunk: &Chunk,
    encoding: &Encoding,
    blending: Option<&BlendingData>,
) -> NamedTag {
    encode_saved_root(
        chunk,
        Vec::new(),
        encoding.registry,
        encoding.tables.as_deref(),
        encoding.shape,
        blending,
        encoding.caches(),
    )
}

/// The bytes of `root` with the chunk's sections in it, unless only the tree can be written.
fn root_bytes(
    root: &NamedTag,
    chunk: &Chunk,
    encoding: &Encoding,
    limits: Limits,
) -> Option<Vec<u8>> {
    let layers = if chunk.lit { LAYER } else { 0 };
    let size_hint = chunk
        .sections
        .iter()
        .map(|s| {
            // Indices of `bits` bits for 4,096 blocks.
            let indices = usize::from(s.blocks.bits()) + usize::from(s.biomes.bits());
            indices * (4096 / 8) + layers + SECTION_ROOM
        })
        .sum();
    nbt::write_named_spliced(root, limits, "sections", size_hint, |out| {
        write_sections(chunk, encoding, out)
    })
}

/// The payload of the list [`encode_sections`] makes. Keys are in a [`Compound`]'s order. False
/// if a name is not plain ASCII.
fn write_sections(chunk: &Chunk, encoding: &Encoding, out: &mut Vec<u8>) -> bool {
    let shape = encoding.shape;
    let base = chunk.min_y() >> 4;
    let count = (0..chunk.sections.len())
        .filter(|&si| shape.has_section(base + si as i32))
        .count();
    out.push(if count == 0 { 0 } else { COMPOUND });
    put_len(out, count);
    let top_sky = highest_shaded_section(chunk);
    for (si, section) in chunk.sections.iter().enumerate() {
        let y = base + si as i32;
        if !shape.has_section(y) {
            continue;
        }
        let (block_light, sky_light) = saved_light(chunk, si, shape, top_sky);
        for (saved, key, sky) in [
            (block_light, "BlockLight", false),
            (sky_light, "SkyLight", true),
        ] {
            if saved {
                put_key(out, BYTE_ARRAY, key);
                put_len(out, LAYER);
                section.light.extend_layer(sky, out);
            }
        }
        put_key(out, BYTE, "Y");
        out.push(y as u8);
        if !write_palettes(section, encoding, out) {
            return false;
        }
        out.push(0);
    }
    true
}

fn write_palettes(section: &Section, encoding: &Encoding, out: &mut Vec<u8>) -> bool {
    let budget = encoding.section_palettes.as_ref();
    put_key(out, COMPOUND, "biomes");
    let write_biomes = |ids: &[u32], words: Option<&[u64]>| {
        put_words(out, words);
        put_key(out, LIST, "palette");
        out.push(STRING);
        put_len(out, ids.len());
        ids.iter()
            .all(|&id| put_name(out, &encoding.biomes.saved_name(id as u16)))
    };
    let plain = match section_nbt::biomes_per_block(section) {
        Some(biomes) => biomes.with_saved_form(None, write_biomes),
        None => section.biomes.with_saved_form(budget, write_biomes),
    };
    if !plain {
        return false;
    }
    out.push(0);
    put_key(out, COMPOUND, "block_states");
    let plain = section.blocks.with_saved_form(budget, |ids, words| {
        put_words(out, words);
        put_key(out, LIST, "palette");
        write_block_palette(ids, encoding, out)
    });
    if !plain {
        return false;
    }
    out.push(0);
    if let Some(budget) = budget {
        section_nbt::report(budget);
    }
    true
}

/// A list of block states, by name alone where [`section_nbt::saved_state`] says so. A list with
/// both forms is one of compounds, each bare name in a compound under the empty key.
fn write_block_palette(ids: &[u32], encoding: &Encoding, out: &mut Vec<u8>) -> bool {
    let state = |id| section_nbt::saved_state(id, encoding.registry, encoding.tables.as_deref());
    let only_names = ids.iter().all(|&id| state(id).is_err());
    out.push(if only_names { STRING } else { COMPOUND });
    put_len(out, ids.len());
    ids.iter().all(|&id| match state(id) {
        Err(name) if only_names => put_name(out, name),
        Err(name) => {
            put_key(out, STRING, "");
            let plain = put_name(out, name);
            out.push(0);
            plain
        }
        Ok(state) => {
            put_key(out, STRING, "id");
            let mut plain = put_name(out, &state.name);
            if !state.properties.is_empty() {
                put_key(out, COMPOUND, "properties");
                for (name, value) in &state.properties {
                    out.push(STRING);
                    plain &= put_name(out, name) && put_name(out, value);
                }
                out.push(0);
            }
            out.push(0);
            plain
        }
    })
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u32).to_be_bytes());
}
/// The type and name of a compound's next value; `key` is one of ours, short ASCII.
fn put_key(out: &mut Vec<u8>, id: u8, key: &str) {
    out.push(id);
    out.extend_from_slice(&(key.len() as u16).to_be_bytes());
    out.extend_from_slice(key.as_bytes());
}
/// A string whose modified UTF-8 is its own bytes; false for any other.
fn put_name(out: &mut Vec<u8>, name: &str) -> bool {
    let Ok(len) = u16::try_from(name.len()) else {
        return false;
    };
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    name.bytes().all(|b| matches!(b, 1..=127))
}
/// A palette's `data`, if it has any.
fn put_words(out: &mut Vec<u8>, words: Option<&[u64]>) {
    let Some(words) = words else {
        return;
    };
    put_key(out, LONG_ARRAY, "data");
    put_len(out, words.len());
    let start = out.len();
    out.resize(start + words.len() * 8, 0);
    for (bytes, word) in out[start..].chunks_exact_mut(8).zip(words) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
}

#[cfg(test)]
#[path = "chunk_bytes_tests.rs"]
mod tests;
