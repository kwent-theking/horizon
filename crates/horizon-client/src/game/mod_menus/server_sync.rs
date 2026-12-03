//! Client side of the `horizon_sync` protocol v1 (docs/horizon-sync-protocol.md): the recipe list,
//! the exact per-input recipe order of recipe-picking menus and item metadata, sent by a
//! server-only helper mod and staged, verified and swapped in whole.
#![allow(dead_code)]

use super::{Game, Menu};
use horizon_protocol::{
    Error, Result,
    buf::Reader,
    item::{Stack, decode_slot_767},
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const HELLO_CHANNEL: &str = "horizon_sync:hello";
const BEGIN_CHANNEL: &str = "horizon_sync:begin";
const PART_CHANNEL: &str = "horizon_sync:part";
const END_CHANNEL: &str = "horizon_sync:end";

const PROTOCOL: i32 = 1;
const MAX_BLOB_BYTES: usize = 64 * 1024 * 1024;
const MAX_PARTS: usize = 1024;
const MAX_PART_BYTES: usize = 256 * 1024;
const MAX_STRING: usize = 32767;

const KIND_RECIPES: u8 = 1;
const KIND_ORDERS: u8 = 2;
const KIND_META: u8 = 3;

const TAG_INGREDIENTS: i32 = 1;
const TAG_RESULT: i32 = 2;
const TAG_SHAPE: i32 = 3;
const TAG_RESULT_FALLBACK: i32 = 4;
const TAG_SERIALIZER: i32 = 5;

const SB_STONECUTTER_CONSUMER: &str = "sophisticatedbackpacks:stonecutter_upgrade";
const AE2_STONECUTTING_CONSUMER: &str = "ae2:pattern_stonecutting";
const CONTAINER_SLOT_BASE: usize = 300;
const MAX_PLAIN_OWN_SLOT: usize = 200;

/// What a `horizon_sync` payload did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) enum Handled {
    /// Not a `horizon_sync` channel.
    Ignored,
    /// Consumed; nothing new for the menus to read.
    Consumed,
    /// A complete blob was verified and swapped in.
    Swapped,
}

#[derive(Debug, PartialEq)]
pub(in crate::game) struct Recipe {
    pub(in crate::game) id: String,
    pub(in crate::game) kind: String,
    pub(in crate::game) serializer: Option<String>,
    /// One list of candidate item names per ingredient slot (empty list: empty slot).
    pub(in crate::game) ingredients: Vec<Vec<String>>,
    /// Width and height of a shaped crafting recipe.
    pub(in crate::game) shape: Option<(i32, i32)>,
    /// The result decoded from the server's item stack bytes.
    pub(in crate::game) result: Option<Stack>,
    /// The result as item name and count, always sent next to the stack bytes.
    pub(in crate::game) result_fallback: Option<(String, i32)>,
}

impl Recipe {
    /// The decoded result, or the name and count fallback resolved to a runtime item id.
    pub(in crate::game) fn result_stack(
        &self,
        resolve: &dyn Fn(&str) -> Option<i32>,
    ) -> Option<Stack> {
        if let Some(stack) = &self.result {
            return Some(stack.clone());
        }
        let (name, count) = self.result_fallback.as_ref()?;
        if *count <= 0 {
            return None;
        }
        Some(Stack::new(resolve(name)?, *count))
    }
}

#[derive(Debug, Default)]
pub(in crate::game) struct Recipes {
    revision: i32,
    list: Vec<Recipe>,
    by_id: HashMap<String, usize>,
}

#[derive(Debug, Default)]
pub(in crate::game) struct Orders {
    revision: i32,
    /// consumer -> input item name -> recipe ids in the menu's own order
    lists: HashMap<String, HashMap<String, Vec<String>>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) struct ItemMeta {
    pub(in crate::game) description_id: String,
    pub(in crate::game) creative_order: Option<i32>,
}

#[derive(Debug, Default)]
pub(in crate::game) struct ItemMetaTable {
    revision: i32,
    items: HashMap<String, ItemMeta>,
}

#[derive(Debug)]
struct Staging {
    revision: i32,
    total: usize,
    parts: usize,
    received: usize,
    data: Vec<u8>,
}

#[derive(Debug, Default)]
pub(in crate::game) struct ServerSync {
    hello: Option<(String, i32)>,
    staging: [Option<Staging>; 3],
    recipes: Recipes,
    orders: Orders,
    meta: ItemMetaTable,
    meta_generation: u64,
}

fn kind_index(kind: u8) -> Option<usize> {
    matches!(kind, KIND_RECIPES | KIND_ORDERS | KIND_META).then(|| usize::from(kind) - 1)
}

fn size(value: i32, max: usize, what: &str) -> Result<usize> {
    usize::try_from(value)
        .ok()
        .filter(|value| *value <= max)
        .ok_or_else(|| Error::new(format!("horizon_sync: {what} {value} out of range")))
}

fn count(reader: &mut Reader<'_>) -> Result<usize> {
    let max = reader.remaining();
    reader.count(max)
}

fn name_table(reader: &mut Reader<'_>) -> Result<Vec<String>> {
    let names = count(reader)?;
    (0..names).map(|_| reader.string(MAX_STRING)).collect()
}

fn indexed<'a>(names: &'a [String], index: i32) -> Result<&'a str> {
    usize::try_from(index)
        .ok()
        .and_then(|index| names.get(index))
        .map(String::as_str)
        .ok_or_else(|| Error::new("horizon_sync: name index out of range"))
}

fn decode_ingredients(bytes: &[u8], names: &[String]) -> Result<Vec<Vec<String>>> {
    let mut reader = Reader::new(bytes);
    let slots = count(&mut reader)?;
    let mut ingredients = Vec::with_capacity(slots);
    for _ in 0..slots {
        let options = count(&mut reader)?;
        let mut slot = Vec::with_capacity(options);
        for _ in 0..options {
            slot.push(indexed(names, reader.varint()?)?.to_owned());
        }
        ingredients.push(slot);
    }
    Ok(ingredients)
}

fn decode_result(bytes: &[u8]) -> Result<Option<Stack>> {
    let mut reader = Reader::new(bytes);
    let stack = decode_slot_767(&mut reader)?;
    if reader.remaining() != 0 {
        return Err(Error::new("horizon_sync: trailing bytes after result stack"));
    }
    Ok(stack)
}

fn decode_pair(bytes: &[u8]) -> Result<(i32, i32)> {
    let mut reader = Reader::new(bytes);
    Ok((reader.varint()?, reader.varint()?))
}

fn decode_fallback(bytes: &[u8], names: &[String]) -> Result<(String, i32)> {
    let (index, amount) = decode_pair(bytes)?;
    Ok((indexed(names, index)?.to_owned(), amount))
}

/// One recipe entry. A field that fails to decode is left out; a broken header drops the entry.
fn decode_recipe(bytes: &[u8], names: &[String]) -> Result<Recipe> {
    let mut reader = Reader::new(bytes);
    let mut recipe = Recipe {
        id: reader.string(MAX_STRING)?,
        kind: reader.string(MAX_STRING)?,
        serializer: None,
        ingredients: Vec::new(),
        shape: None,
        result: None,
        result_fallback: None,
    };
    let fields = count(&mut reader)?;
    for _ in 0..fields {
        let tag = reader.varint()?;
        let length = count(&mut reader)?;
        let body = reader.bytes(length)?;
        match tag {
            TAG_INGREDIENTS => {
                recipe.ingredients = decode_ingredients(body, names).unwrap_or_default();
            }
            TAG_RESULT => match decode_result(body) {
                Ok(stack) => recipe.result = stack,
                Err(error) => log::debug!("horizon_sync: recipe {} result: {error}", recipe.id),
            },
            TAG_SHAPE => recipe.shape = decode_pair(body).ok(),
            TAG_RESULT_FALLBACK => recipe.result_fallback = decode_fallback(body, names).ok(),
            TAG_SERIALIZER => {
                let mut field = Reader::new(body);
                recipe.serializer = field.string(MAX_STRING).ok();
            }
            _ => {}
        }
    }
    Ok(recipe)
}

fn decode_recipes(bytes: &[u8], revision: i32) -> Result<Recipes> {
    let mut reader = Reader::new(bytes);
    let names = name_table(&mut reader)?;
    let entries = count(&mut reader)?;
    let mut recipes = Recipes {
        revision,
        ..Recipes::default()
    };
    for _ in 0..entries {
        let length = count(&mut reader)?;
        let entry = reader.bytes(length)?;
        match decode_recipe(entry, &names) {
            Ok(recipe) => {
                recipes.by_id.insert(recipe.id.clone(), recipes.list.len());
                recipes.list.push(recipe);
            }
            Err(error) => log::debug!("horizon_sync: recipe entry dropped: {error}"),
        }
    }
    Ok(recipes)
}

fn decode_orders(bytes: &[u8], revision: i32) -> Result<Orders> {
    let mut reader = Reader::new(bytes);
    let names = name_table(&mut reader)?;
    let lists = count(&mut reader)?;
    let mut orders = Orders {
        revision,
        ..Orders::default()
    };
    for _ in 0..lists {
        let consumer = reader.string(MAX_STRING)?;
        let input = indexed(&names, reader.varint()?)?.to_owned();
        let recipes = count(&mut reader)?;
        let ids = (0..recipes)
            .map(|_| reader.string(MAX_STRING))
            .collect::<Result<Vec<_>>>()?;
        orders.lists.entry(consumer).or_default().insert(input, ids);
    }
    Ok(orders)
}

fn decode_meta(bytes: &[u8], revision: i32) -> Result<ItemMetaTable> {
    let mut reader = Reader::new(bytes);
    let items = count(&mut reader)?;
    let mut table = ItemMetaTable {
        revision,
        ..ItemMetaTable::default()
    };
    for _ in 0..items {
        let name = reader.string(MAX_STRING)?;
        let description_id = reader.string(MAX_STRING)?;
        let order = reader.varint()?;
        table.items.insert(
            name,
            ItemMeta {
                description_id,
                creative_order: order.checked_sub(1).filter(|order| *order >= 0),
            },
        );
    }
    Ok(table)
}

impl ServerSync {
    /// Routes one `horizon_sync:*` payload. An error means the payload was malformed: its blob
    /// in progress is dropped and the previous complete blob stays.
    pub(in crate::game) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<Handled> {
        match channel {
            HELLO_CHANNEL => self.hello(bytes).map(|()| Handled::Consumed),
            BEGIN_CHANNEL => self.begin(bytes).map(|()| Handled::Consumed),
            PART_CHANNEL => self.part(bytes).map(|()| Handled::Consumed),
            END_CHANNEL => self.end(bytes),
            _ => Ok(Handled::Ignored),
        }
    }

    fn hello(&mut self, bytes: &[u8]) -> Result<()> {
        let mut reader = Reader::new(bytes);
        let protocol = reader.varint()?;
        let version = reader.string(MAX_STRING)?;
        let revision = reader.varint()?;
        if protocol != PROTOCOL {
            log::debug!("horizon_sync: unsupported protocol {protocol} ignored");
            return Ok(());
        }
        log::info!("horizon_sync: hello v1");
        self.hello = Some((version, revision));
        Ok(())
    }

    fn begin(&mut self, bytes: &[u8]) -> Result<()> {
        let mut reader = Reader::new(bytes);
        let revision = reader.varint()?;
        let kind = reader.u8()?;
        let total = reader.varint()?;
        let parts = reader.varint()?;
        let Some(index) = kind_index(kind) else {
            return Ok(());
        };
        self.staging[index] = None;
        let total = size(total, MAX_BLOB_BYTES, "blob length")?;
        let parts = size(parts, MAX_PARTS, "part count")?;
        self.staging[index] = Some(Staging {
            revision,
            total,
            parts,
            received: 0,
            data: Vec::with_capacity(total.min(MAX_PART_BYTES)),
        });
        Ok(())
    }

    fn part(&mut self, bytes: &[u8]) -> Result<()> {
        let mut reader = Reader::new(bytes);
        let revision = reader.varint()?;
        let kind = reader.u8()?;
        let part = reader.varint()?;
        let length = reader.count(MAX_PART_BYTES)?;
        let body = reader.bytes(length)?;
        let Some(index) = kind_index(kind) else {
            return Ok(());
        };
        let staged = self.staging[index].as_mut();
        let result = match staged {
            Some(staging) => Self::stage(staging, revision, part, body),
            None => Err(Error::new("horizon_sync: part without begin")),
        };
        if result.is_err() {
            self.staging[index] = None;
        }
        result
    }

    fn stage(staging: &mut Staging, revision: i32, part: i32, body: &[u8]) -> Result<()> {
        if revision != staging.revision {
            return Err(Error::new("horizon_sync: part of another revision"));
        }
        if usize::try_from(part).ok() != Some(staging.received) || staging.received >= staging.parts
        {
            return Err(Error::new("horizon_sync: part out of order"));
        }
        if staging.data.len() + body.len() > staging.total {
            return Err(Error::new("horizon_sync: parts exceed the announced length"));
        }
        staging.data.extend_from_slice(body);
        staging.received += 1;
        Ok(())
    }

    fn end(&mut self, bytes: &[u8]) -> Result<Handled> {
        let mut reader = Reader::new(bytes);
        let revision = reader.varint()?;
        let kind = reader.u8()?;
        let hash = reader.bytes(32)?;
        let Some(index) = kind_index(kind) else {
            return Ok(Handled::Consumed);
        };
        let Some(staging) = self.staging[index].take() else {
            return Err(Error::new("horizon_sync: end without begin"));
        };
        if staging.revision != revision
            || staging.received != staging.parts
            || staging.data.len() != staging.total
        {
            return Err(Error::new("horizon_sync: incomplete blob"));
        }
        if Sha256::digest(&staging.data).as_slice() != hash {
            return Err(Error::new("horizon_sync: blob checksum mismatch"));
        }
        self.swap(kind, &staging.data, revision)?;
        Ok(Handled::Swapped)
    }

    fn swap(&mut self, kind: u8, blob: &[u8], revision: i32) -> Result<()> {
        match kind {
            KIND_RECIPES => {
                let recipes = decode_recipes(blob, revision)?;
                log::info!(
                    "horizon_sync: recipes revision {revision} entries {}",
                    recipes.list.len()
                );
                self.recipes = recipes;
            }
            KIND_ORDERS => self.orders = decode_orders(blob, revision)?,
            KIND_META => {
                self.meta = decode_meta(blob, revision)?;
                self.meta_generation += 1;
            }
            _ => {}
        }
        Ok(())
    }

    pub(in crate::game) fn hello_info(&self) -> Option<(&str, i32)> {
        self.hello
            .as_ref()
            .map(|(version, revision)| (version.as_str(), *revision))
    }

    pub(in crate::game) fn recipes(&self) -> &[Recipe] {
        &self.recipes.list
    }

    pub(in crate::game) fn recipes_revision(&self) -> i32 {
        self.recipes.revision
    }

    pub(in crate::game) fn recipe(&self, id: &str) -> Option<&Recipe> {
        self.recipes.by_id.get(id).map(|index| &self.recipes.list[*index])
    }

    /// Recipe ids in the exact order the consumer's menu indexes them for one input item.
    pub(in crate::game) fn recipe_order(&self, consumer: &str, input: &str) -> Option<&[String]> {
        self.orders
            .lists
            .get(consumer)?
            .get(input)
            .map(Vec::as_slice)
    }

    pub(in crate::game) fn orders_revision(&self) -> i32 {
        self.orders.revision
    }

    pub(in crate::game) fn item_meta(&self, name: &str) -> Option<&ItemMeta> {
        self.meta.items.get(name)
    }

    pub(in crate::game) fn meta_revision(&self) -> i32 {
        self.meta.revision
    }

    /// Counts item metadata swaps; 0 until the first one arrives.
    pub(in crate::game) fn meta_generation(&self) -> u64 {
        self.meta_generation
    }
}

impl Game<'_> {
    /// Feeds the synchronized server data into the menus that need it.
    pub(super) fn sync_server_sync_context(&mut self) {
        self.feed_backpack_stonecutters();
        self.feed_pattern_stonecutting();
    }

    fn item_name_in_slot(&self, index: usize) -> Option<String> {
        self.mod_menu_slots()
            .get(index)
            .and_then(Option::as_ref)
            .map(|stack| stack.item.to_string())
    }

    fn server_recipe_order(&self, consumer: &str, input: &str) -> Option<Vec<String>> {
        let remote = self.remote.as_ref()?;
        remote
            .server_sync
            .recipe_order(consumer, input)
            .map(<[String]>::to_vec)
    }

    /// The (ordinal, recipe id, result) triples for a recipe order; an ordinal is the position
    /// in the server's list, so a recipe without a known result is skipped, not renumbered.
    fn server_order_results(&self, order: &[String]) -> Vec<(i32, String, Stack)> {
        let Some(remote) = self.remote.as_ref() else {
            return Vec::new();
        };
        let items = remote.builtin.get("minecraft:item");
        let resolve = |name: &str| items.and_then(|items| items.id(name));
        order
            .iter()
            .enumerate()
            .filter_map(|(ordinal, id)| {
                let stack = remote.server_sync.recipe(id)?.result_stack(&resolve)?;
                Some((i32::try_from(ordinal).ok()?, id.clone(), stack))
            })
            .collect()
    }

    fn feed_backpack_stonecutters(&mut self) {
        let sources = match self.mod_menu() {
            Some(Menu::Equipment(state)) => state.upgrade_recipe_sources(),
            _ => return,
        };
        for (upgrade, input_slot, _) in sources {
            let recipes = input_slot
                .checked_sub(CONTAINER_SLOT_BASE)
                .filter(|index| *index < MAX_PLAIN_OWN_SLOT)
                .and_then(|index| self.item_name_in_slot(index))
                .and_then(|input| self.server_recipe_order(SB_STONECUTTER_CONSUMER, &input))
                .map(|order| self.server_order_results(&order))
                .unwrap_or_default();
            if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
                state.set_upgrade_recipes_for(upgrade, recipes);
            }
        }
    }

    fn feed_pattern_stonecutting(&mut self) {
        let input_slot = match self.mod_menu() {
            Some(Menu::Ae2Extra(state)) => state.stonecutting_input_slot(),
            _ => return,
        };
        let Some(input_slot) = input_slot else {
            return;
        };
        let recipes = self
            .item_name_in_slot(input_slot)
            .and_then(|input| self.server_recipe_order(AE2_STONECUTTING_CONSUMER, &input))
            .unwrap_or_default();
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu_mut() {
            state.set_stonecutting_recipes(recipes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::Writer;

    const REVISION: i32 = 7;

    fn sha(data: &[u8]) -> Vec<u8> {
        Sha256::digest(data).to_vec()
    }

    fn begin_bytes(revision: i32, kind: u8, total: usize, parts: usize) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(revision);
        w.u8(kind);
        w.varint(total as i32);
        w.varint(parts as i32);
        w.data
    }

    fn part_bytes(revision: i32, kind: u8, index: usize, body: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(revision);
        w.u8(kind);
        w.varint(index as i32);
        w.byte_array(body);
        w.data
    }

    fn end_bytes(revision: i32, kind: u8, hash: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(revision);
        w.u8(kind);
        w.bytes(hash);
        w.data
    }

    fn send(sync: &mut ServerSync, revision: i32, kind: u8, blob: &[u8], chunk: usize) -> Handled {
        let pieces = blob.chunks(chunk).collect::<Vec<_>>();
        sync.payload(BEGIN_CHANNEL, &begin_bytes(revision, kind, blob.len(), pieces.len()))
            .unwrap();
        for (index, piece) in pieces.iter().enumerate() {
            sync.payload(PART_CHANNEL, &part_bytes(revision, kind, index, piece))
                .unwrap();
        }
        sync.payload(END_CHANNEL, &end_bytes(revision, kind, &sha(blob)))
            .unwrap()
    }

    fn field(w: &mut Writer, tag: i32, body: &[u8]) {
        w.varint(tag);
        w.byte_array(body);
    }

    fn pair(a: i32, b: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(a);
        w.varint(b);
        w.data
    }

    fn stack_bytes(count: i32, item: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(count);
        w.varint(item);
        w.varint(0);
        w.varint(0);
        w.data
    }

    fn ingredients_bytes() -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(2);
        w.varint(2);
        w.varint(0);
        w.varint(1);
        w.varint(1);
        w.varint(0);
        w.data
    }

    fn recipe_entry(id: &str, result: Option<&[u8]>, extra_tag: bool) -> Vec<u8> {
        let mut w = Writer::new();
        w.string(id);
        w.string("minecraft:crafting_shaped");
        let mut fields = Writer::new();
        let mut count = 3;
        field(&mut fields, TAG_INGREDIENTS, &ingredients_bytes());
        field(&mut fields, TAG_SHAPE, &pair(2, 1));
        field(&mut fields, TAG_RESULT_FALLBACK, &pair(1, 3));
        if let Some(result) = result {
            field(&mut fields, TAG_RESULT, result);
            count += 1;
        }
        if extra_tag {
            field(&mut fields, 99, b"unknown payload");
            count += 1;
        }
        w.varint(count);
        w.bytes(&fields.data);
        w.data
    }

    fn recipes_blob(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(2);
        w.string("minecraft:stick");
        w.string("minecraft:cobblestone");
        w.varint(entries.len() as i32);
        for entry in entries {
            w.byte_array(entry);
        }
        w.data
    }

    fn orders_blob() -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(1);
        w.string("minecraft:cobblestone");
        w.varint(2);
        w.string(AE2_STONECUTTING_CONSUMER);
        w.varint(0);
        w.varint(2);
        w.string("minecraft:a");
        w.string("minecraft:b");
        w.string(SB_STONECUTTER_CONSUMER);
        w.varint(0);
        w.varint(1);
        w.string("minecraft:b");
        w.data
    }

    fn meta_blob() -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(2);
        w.string("minecraft:stone");
        w.string("block.minecraft.stone");
        w.varint(5);
        w.string("minecraft:dirt");
        w.string("block.minecraft.dirt");
        w.varint(0);
        w.data
    }

    #[test]
    fn hello_v1_is_recorded() {
        let mut sync = ServerSync::default();
        let mut w = Writer::new();
        w.varint(1);
        w.string("0.1.0");
        w.varint(3);
        assert_eq!(sync.payload(HELLO_CHANNEL, &w.data).unwrap(), Handled::Consumed);
        assert_eq!(sync.hello_info(), Some(("0.1.0", 3)));
        assert_eq!(sync.payload("other:channel", &w.data).unwrap(), Handled::Ignored);
    }

    #[test]
    fn begin_part_end_swaps_recipes_across_several_parts() {
        let mut sync = ServerSync::default();
        let blob = recipes_blob(&[recipe_entry("a:one", Some(&stack_bytes(2, 5)), false)]);
        assert_eq!(send(&mut sync, REVISION, KIND_RECIPES, &blob, 7), Handled::Swapped);
        assert_eq!(sync.recipes_revision(), REVISION);
        let recipe = sync.recipe("a:one").unwrap();
        assert_eq!(recipe.kind, "minecraft:crafting_shaped");
        assert_eq!(
            recipe.ingredients,
            vec![
                vec!["minecraft:stick".to_owned(), "minecraft:cobblestone".to_owned()],
                vec!["minecraft:stick".to_owned()]
            ]
        );
        assert_eq!(recipe.shape, Some((2, 1)));
        assert_eq!(recipe.result.as_ref().map(|stack| stack.count), Some(2));
        assert_eq!(
            recipe.result_fallback,
            Some(("minecraft:cobblestone".to_owned(), 3))
        );
        assert_eq!(sync.recipes().len(), 1);
    }

    #[test]
    fn wrong_sha_drops_the_blob_and_keeps_the_previous_one() {
        let mut sync = ServerSync::default();
        let first = recipes_blob(&[recipe_entry("a:one", None, false)]);
        send(&mut sync, 1, KIND_RECIPES, &first, 64);
        let second = recipes_blob(&[
            recipe_entry("b:one", None, false),
            recipe_entry("b:two", None, false),
        ]);
        sync.payload(BEGIN_CHANNEL, &begin_bytes(2, KIND_RECIPES, second.len(), 1))
            .unwrap();
        sync.payload(PART_CHANNEL, &part_bytes(2, KIND_RECIPES, 0, &second))
            .unwrap();
        let mut bad = sha(&second);
        bad[0] ^= 0xFF;
        assert!(sync.payload(END_CHANNEL, &end_bytes(2, KIND_RECIPES, &bad)).is_err());
        assert_eq!(sync.recipes_revision(), 1);
        assert!(sync.recipe("a:one").is_some());
        assert!(sync.recipe("b:one").is_none());
    }

    #[test]
    fn a_new_begin_drops_the_unfinished_blob() {
        let mut sync = ServerSync::default();
        let stale = recipes_blob(&[recipe_entry("stale:one", None, false)]);
        sync.payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, stale.len(), 2))
            .unwrap();
        sync.payload(PART_CHANNEL, &part_bytes(1, KIND_RECIPES, 0, &stale[..4]))
            .unwrap();
        let fresh = recipes_blob(&[recipe_entry("fresh:one", None, false)]);
        assert_eq!(send(&mut sync, 2, KIND_RECIPES, &fresh, 1024), Handled::Swapped);
        assert!(sync.recipe("fresh:one").is_some());
        assert!(sync.recipe("stale:one").is_none());
        let late = part_bytes(1, KIND_RECIPES, 1, &stale[4..]);
        assert!(sync.payload(PART_CHANNEL, &late).is_err());
    }

    #[test]
    fn an_incomplete_blob_is_not_swapped() {
        let mut sync = ServerSync::default();
        let blob = recipes_blob(&[recipe_entry("a:one", None, false)]);
        sync.payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, blob.len(), 2))
            .unwrap();
        sync.payload(PART_CHANNEL, &part_bytes(1, KIND_RECIPES, 0, &blob))
            .unwrap();
        assert!(sync.payload(END_CHANNEL, &end_bytes(1, KIND_RECIPES, &sha(&blob))).is_err());
        assert!(sync.recipes().is_empty());
    }

    #[test]
    fn unknown_field_tags_are_skipped_by_length() {
        let mut sync = ServerSync::default();
        let blob = recipes_blob(&[
            recipe_entry("a:one", Some(&stack_bytes(1, 4)), true),
            recipe_entry("a:two", None, false),
        ]);
        send(&mut sync, REVISION, KIND_RECIPES, &blob, 4096);
        assert_eq!(sync.recipes().len(), 2);
        let one = sync.recipe("a:one").unwrap();
        assert_eq!(one.shape, Some((2, 1)));
        assert!(one.result.is_some());
        assert!(sync.recipe("a:two").is_some());
    }

    #[test]
    fn bad_result_bytes_fall_back_to_the_name_and_count() {
        let mut sync = ServerSync::default();
        let blob = recipes_blob(&[recipe_entry("a:one", Some(&[0x05, 0xFF]), false)]);
        send(&mut sync, REVISION, KIND_RECIPES, &blob, 4096);
        let recipe = sync.recipe("a:one").unwrap();
        assert!(recipe.result.is_none());
        let resolve = |name: &str| (name == "minecraft:cobblestone").then_some(21);
        let stack = recipe.result_stack(&resolve).unwrap();
        assert_eq!((stack.item, stack.count), (21, 3));
        assert!(recipe.result_stack(&|_: &str| None).is_none());
    }

    #[test]
    fn caps_are_rejected() {
        let mut sync = ServerSync::default();
        assert!(sync
            .payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, MAX_BLOB_BYTES + 1, 1))
            .is_err());
        assert!(sync
            .payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, 10, MAX_PARTS + 1))
            .is_err());
        sync.payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, 10, 1))
            .unwrap();
        let oversized = vec![0u8; MAX_PART_BYTES + 1];
        assert!(sync
            .payload(PART_CHANNEL, &part_bytes(1, KIND_RECIPES, 0, &oversized))
            .is_err());
        sync.payload(BEGIN_CHANNEL, &begin_bytes(1, KIND_RECIPES, 2, 1))
            .unwrap();
        assert!(sync
            .payload(PART_CHANNEL, &part_bytes(1, KIND_RECIPES, 0, &[0, 0, 0]))
            .is_err());
    }

    #[test]
    fn orders_are_decoded_per_consumer_and_input() {
        let mut sync = ServerSync::default();
        send(&mut sync, REVISION, KIND_ORDERS, &orders_blob(), 16);
        assert_eq!(sync.orders_revision(), REVISION);
        assert_eq!(
            sync.recipe_order(AE2_STONECUTTING_CONSUMER, "minecraft:cobblestone"),
            Some(&["minecraft:a".to_owned(), "minecraft:b".to_owned()][..])
        );
        assert_eq!(
            sync.recipe_order(SB_STONECUTTER_CONSUMER, "minecraft:cobblestone"),
            Some(&["minecraft:b".to_owned()][..])
        );
        assert!(sync.recipe_order(SB_STONECUTTER_CONSUMER, "minecraft:stone").is_none());
        assert!(sync.recipe_order("minecraft:stonecutter", "minecraft:cobblestone").is_none());
    }

    #[test]
    fn item_meta_is_decoded_and_counts_generations() {
        let mut sync = ServerSync::default();
        assert_eq!(sync.meta_generation(), 0);
        send(&mut sync, REVISION, KIND_META, &meta_blob(), 1000);
        assert_eq!(sync.meta_generation(), 1);
        assert_eq!(
            sync.item_meta("minecraft:stone"),
            Some(&ItemMeta {
                description_id: "block.minecraft.stone".into(),
                creative_order: Some(4)
            })
        );
        assert_eq!(sync.item_meta("minecraft:dirt").unwrap().creative_order, None);
        assert!(sync.item_meta("minecraft:air").is_none());
    }
}
