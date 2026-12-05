//! ME storage screens in AE2 19.2.18 (Minecraft 1.21.1).
use std::collections::{BTreeMap, HashMap};

use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_protocol::buf::{Reader, Writer};
use horizon_protocol::item::Stack;
use horizon_protocol::{Error, Result};

pub(super) const ID: &str = "ae2:item_terminal";
pub(super) const CHEST_ID: &str = "ae2:basic_cell_chest";
pub(super) const WIRELESS_ID: &str = "ae2:wirelessterm";
pub(super) const PORTABLE_ITEM_ID: &str = "ae2:portable_item_cell";
pub(super) const PORTABLE_FLUID_ID: &str = "ae2:portable_fluid_cell";
const TOOLBOX_SLOTS: usize = 9;
pub(super) const SIZE: (f32, f32) = (195.0, 152.0);
const COLUMNS: usize = 9;
const CELL: f32 = 18.0;
const GRID: (f32, f32) = (8.0, 18.0);
pub(super) const SEARCH: [f32; 4] = [80.0, 4.0, 89.0, 12.0];
const CRAFTING_STATUS: [f32; 4] = [171.0, -5.0, 20.0, 20.0];
const SCROLL_X: f32 = 175.0;
const VIEW_CELLS_X: f32 = 197.0;
const TOOLBAR_X: f32 = -18.0;
const TOOLBAR_TOP: f32 = 5.0;
const TOOLBAR_STEP: f32 = 19.0;
const INTERACTION: &str = "ae2:me_interaction";
const CONFIG_VALUE: &str = "ae2:config_value";
const MAX_SEARCH: usize = 128;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Variant {
    #[default]
    Wired,
    Chest,
    Wireless,
    PortableItem,
    PortableFluid,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        match id {
            ID => Some(Self::Wired),
            CHEST_ID => Some(Self::Chest),
            WIRELESS_ID => Some(Self::Wireless),
            PORTABLE_ITEM_ID => Some(Self::PortableItem),
            PORTABLE_FLUID_ID => Some(Self::PortableFluid),
            _ => None,
        }
    }

    fn view_slots(self) -> usize {
        if self == Self::Wired { 5 } else { 0 }
    }

    fn upgrades(self) -> usize {
        match self {
            Self::Wireless => 2,
            Self::PortableItem => 4,
            Self::PortableFluid => 3,
            _ => 0,
        }
    }

    pub(super) fn base_slots(self) -> usize {
        self.view_slots() + self.upgrades()
    }

    fn type_filter(self) -> bool {
        matches!(self, Self::Wired | Self::Wireless)
    }

    fn auto_crafting(self) -> bool {
        !matches!(self, Self::PortableItem | Self::PortableFluid)
    }
}

/// AE2 wraps its host locator with the codec's fully qualified class name.
pub(super) fn inventory_locator_slot(extra: &[u8]) -> Option<usize> {
    let mut reader = Reader::new(extra);
    if reader.string(256).ok()? != "appeng.menu.locator.InventoryItemLocator" {
        return None;
    }
    let slot = usize::try_from(reader.i32().ok()?).ok()?;
    (slot < 36 || slot == 40).then_some(slot)
}

#[derive(Clone, Debug)]
pub(super) struct Key {
    pub(super) name: String,
    pub(super) resource: String,
    pub(super) item: Option<Stack>,
}

struct Update {
    serial: i64,
    key: Option<(i32, Key)>,
    stored: i64,
    requestable: i64,
    craftable: bool,
}

#[derive(Debug)]
pub(super) struct Entry {
    key_type: i32,
    pub(super) key: Key,
    pub(super) stored: i64,
    pub(super) requestable: i64,
    pub(super) craftable: bool,
}

pub(super) enum Click {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
}

#[derive(Clone, Copy)]
#[repr(i32)]
enum Action {
    Pickup = 0,
    Split = 1,
    Duplicate = 2,
    ShiftClick = 3,
    FillItem = 8,
    FillEntireItem = 10,
    FillEntireItemMoveToPlayer = 11,
    EmptyItem = 12,
    EmptyEntireItem = 13,
    MoveRegion = 14,
    PickupSingle = 15,
    RollUp = 16,
    RollDown = 17,
    AutoCraft = 18,
}

#[derive(Default)]
pub(in crate::game) struct State {
    variant: Variant,
    toolbox: bool,
    toolbox_slot: Option<usize>,
    held_slot: Option<usize>,
    entries: BTreeMap<i64, Entry>,
    visible: Vec<i64>,
    key_types: BTreeMap<i32, bool>,
    search: String,
    search_focus: bool,
    rows: usize,
    scroll_row: usize,
    available_rows: usize,
    size_mode: usize,
    sort: usize,
    view: usize,
    descending: bool,
    crafting_jobs: Option<i32>,
    connected: bool,
    link_received: bool,
    connection_status: Option<String>,
    inventory_received: bool,
    decode_errors: usize,
    type_filters_open: bool,
    scrollbar_dragging: bool,
    embedded: bool,
    pattern_terminal: bool,
    pub(super) encoding_mode: i16,
    pub(super) substitute: bool,
    pub(super) substitute_fluids: bool,
    pub(super) stonecutting_recipe: Option<String>,
}

#[derive(serde::Serialize)]
pub(super) struct Diagnostics<'a> {
    connected: bool,
    link_received: bool,
    reason: Option<&'a str>,
    inventory_received: bool,
    cached_entries: usize,
    key_types: &'a BTreeMap<i32, bool>,
    decode_errors: usize,
    held_slot: Option<usize>,
    toolbox_slot: Option<usize>,
}

fn slot_at(height: f32, internal: usize) -> Option<(f32, f32)> {
    match internal {
        0..=8 => Some((8.0 + internal as f32 * CELL, height - 26.0)),
        9..=35 => {
            let index = internal - 9;
            Some((
                8.0 + (index % COLUMNS) as f32 * CELL,
                height - 84.0 + (index / COLUMNS) as f32 * CELL,
            ))
        }
        _ => None,
    }
}

fn in_rect((x, y): (f32, f32), [left, top, width, height]: [f32; 4]) -> bool {
    x >= left && y >= top && x < left + width && y < top + height
}

fn grid_at(index: usize) -> (f32, f32) {
    (
        GRID.0 + (index % COLUMNS) as f32 * CELL,
        GRID.1 + (index / COLUMNS) as f32 * CELL,
    )
}

fn send_interaction(container_id: i32, serial: i64, action: Action) -> Click {
    let mut writer = Writer::new();
    writer.i32(container_id);
    writer.varlong(serial);
    writer.varint(action as i32);
    Click::Send(INTERACTION, writer.data)
}

fn send_config(name: &str, value: &str) -> Click {
    let mut writer = Writer::new();
    writer.string(name);
    writer.string(value);
    Click::Send(CONFIG_VALUE, writer.data)
}

const SORTS: [&str; 3] = ["NAME", "AMOUNT", "MOD"];
const VIEWS: [&str; 3] = ["ALL", "STORED", "CRAFTABLE"];

impl State {
    pub(super) fn new(variant: Variant, extra: &[u8], toolbox_slot: Option<usize>) -> Self {
        Self {
            variant,
            toolbox: toolbox_slot.is_some(),
            toolbox_slot,
            held_slot: inventory_locator_slot(extra),
            ..Self::default()
        }
    }

    pub(super) fn embedded(variant: Variant, pattern_terminal: bool) -> Self {
        Self {
            variant,
            embedded: true,
            pattern_terminal,
            ..Self::default()
        }
    }

    pub(super) fn contains_extension(&self, pos: (f32, f32)) -> bool {
        (0..5).any(|index| self.toolbar_rect(index).is_some_and(|r| in_rect(pos, r)))
            || (self.type_filters_open
                && (0..self.key_types.len()).any(|index| in_rect(pos, type_rect(index))))
            || (self.variant.auto_crafting() && in_rect(pos, CRAFTING_STATUS))
    }

    pub(super) fn slot_count(&self) -> usize {
        self.variant.base_slots() + if self.toolbox { TOOLBOX_SLOTS } else { 0 }
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match count.checked_sub(self.variant.base_slots() + 36)? {
            0 => self.toolbox = false,
            TOOLBOX_SLOTS => self.toolbox = true,
            _ => return None,
        }
        Some(self.slot_count())
    }

    pub(super) fn set_toolbox_slot(&mut self, slot: Option<usize>) {
        self.toolbox_slot = slot;
    }

    pub(super) fn slot_locked(&self, slot: usize) -> bool {
        // The GUI represents vanilla's offhand index 40 as internal slot 504.
        let raw_slot = if slot == 504 { 40 } else { slot };
        self.held_slot == Some(raw_slot) || (self.toolbox && self.toolbox_slot == Some(raw_slot))
    }

    fn toolbar_rect(&self, index: usize) -> Option<[f32; 4]> {
        let view = self.variant.auto_crafting();
        let types = self.variant.type_filter();
        if (index == 1 && !view) || (index == 2 && !types) || (index == 4 && self.embedded) {
            return None;
        }
        Some(toolbar_rect(
            index - usize::from(index > 1 && !view) - usize::from(index > 2 && !types),
        ))
    }

    pub(super) fn diagnostics(&self) -> Diagnostics<'_> {
        Diagnostics {
            connected: self.connected,
            link_received: self.link_received,
            reason: self.connection_status.as_deref().map(|reason| {
                let end = reason
                    .char_indices()
                    .nth(128)
                    .map_or(reason.len(), |(i, _)| i);
                &reason[..end]
            }),
            inventory_received: self.inventory_received,
            cached_entries: self.entries.len(),
            key_types: &self.key_types,
            decode_errors: self.decode_errors,
            held_slot: self.held_slot,
            toolbox_slot: if self.toolbox {
                self.toolbox_slot
            } else {
                None
            },
        }
    }

    pub(super) fn record_decode_error(&mut self) -> bool {
        self.decode_errors = self.decode_errors.saturating_add(1);
        self.decode_errors == 1
    }

    pub(super) fn apply_payload(
        &mut self,
        container_id: i32,
        channel: &str,
        data: &[u8],
        mut decode_key: impl FnMut(i32, &mut Reader<'_>) -> Result<Key>,
    ) -> Result<bool> {
        let mut reader = Reader::new(data);
        match channel {
            "ae2:me_inventory_update" => {
                if reader.varint()? != container_id {
                    return Ok(false);
                }
                let full = reader.bool()?;
                let count = reader.count((i16::MAX as usize).min(reader.remaining() / 5))?;
                let mut changes = Vec::with_capacity(count);
                for _ in 0..count {
                    let serial = reader.varlong()?;
                    let key = if reader.bool()? {
                        let key_type = reader.varint()?;
                        Some((key_type, decode_key(key_type, &mut reader)?))
                    } else {
                        None
                    };
                    changes.push(Update {
                        serial,
                        key,
                        stored: reader.varlong()?,
                        requestable: reader.varlong()?,
                        craftable: reader.bool()?,
                    });
                }
                trailing(&reader)?;
                self.inventory_received = true;
                if full {
                    self.entries.clear();
                }
                for update in changes {
                    self.apply_entry(update);
                }
            }
            CONFIG_VALUE => {
                let setting = reader.string(32767)?;
                let value = reader.string(32767)?;
                trailing(&reader)?;
                match setting.as_str() {
                    "sort_by" => {
                        if let Some(sort) = SORTS.iter().position(|v| *v == value) {
                            self.sort = sort;
                        }
                    }
                    "view_mode" => {
                        if let Some(view) = VIEWS.iter().position(|v| *v == value) {
                            self.view = view;
                        }
                    }
                    "sort_direction" => match value.as_str() {
                        "ASCENDING" => self.descending = false,
                        "DESCENDING" => self.descending = true,
                        _ => {}
                    },
                    _ => return Ok(false),
                }
            }
            "ae2:" => {
                if reader.varint()? != container_id {
                    return Ok(false);
                }
                let len = reader.count(data.len())?;
                let mut fields = Reader::new(reader.bytes(len)?);
                trailing(&reader)?;
                let mut jobs = self.crafting_jobs;
                let mut key_types = None;
                let mut mode = self.encoding_mode;
                let mut substitute = self.substitute;
                let mut substitute_fluids = self.substitute_fluids;
                let mut stonecutting_recipe = self.stonecutting_recipe.clone();
                loop {
                    match fields.i16()? {
                        -1 => break,
                        100 => jobs = Some(fields.i32()?).filter(|&n| n >= 0),
                        101 => {
                            let count = fields.count(128)?;
                            let mut types = BTreeMap::new();
                            for _ in 0..count {
                                types.insert(fields.varint()?, fields.bool()?);
                            }
                            key_types = Some(types);
                        }
                        94 if self.pattern_terminal => {
                            stonecutting_recipe = if fields.bool()? {
                                Some(fields.string(32767)?)
                            } else {
                                None
                            };
                        }
                        95 if self.pattern_terminal => substitute_fluids = fields.bool()?,
                        96 if self.pattern_terminal => substitute = fields.bool()?,
                        97 if self.pattern_terminal => {
                            mode = fields.i16()?;
                            if !(0..=3).contains(&mode) {
                                return Err(Error::new("invalid AE2 pattern encoding mode"));
                            }
                        }
                        id => return Err(Error::new(format!("unknown AE2 terminal field {id}"))),
                    }
                }
                gui_sync_end(&mut fields)?;
                self.encoding_mode = mode;
                self.substitute = substitute;
                self.substitute_fluids = substitute_fluids;
                self.stonecutting_recipe = stonecutting_recipe;
                self.crafting_jobs = jobs;
                if let Some(key_types) = key_types {
                    self.key_types = key_types;
                }
            }
            "ae2:set_link_status" => {
                let connected = reader.bool()?;
                let description = if reader.bool()? {
                    let tag = reader.nbt()?;
                    let language = [
                        ("gui.ae2.OutOfPower".into(), "Out of Power".into()),
                        ("gui.ae2.NoChannel".into(), "Missing Channel".into()),
                    ]
                    .into();
                    Some(horizon_protocol::text::plain(&tag, &language))
                } else {
                    None
                };
                trailing(&reader)?;
                self.connected = connected;
                self.link_received = true;
                self.connection_status = description;
            }
            _ => return Ok(false),
        }
        self.refresh();
        Ok(true)
    }

    fn apply_entry(&mut self, change: Update) {
        if change.stored <= 0 && change.requestable <= 0 && !change.craftable {
            self.entries.remove(&change.serial);
            return;
        }
        if let Some((key_type, key)) = change.key {
            self.entries.insert(
                change.serial,
                Entry {
                    key_type,
                    key,
                    stored: change.stored,
                    requestable: change.requestable,
                    craftable: change.craftable,
                },
            );
        } else if let Some(entry) = self.entries.get_mut(&change.serial) {
            entry.stored = change.stored;
            entry.requestable = change.requestable;
            entry.craftable = change.craftable;
        }
    }

    fn refresh(&mut self) {
        let search = self.search.to_lowercase();
        let alternatives: Vec<_> = search
            .split_terminator('|')
            .map(|alternative| alternative.split_whitespace().collect::<Vec<_>>())
            .collect();
        let mut names = HashMap::new();
        self.visible.clear();
        for (&serial, entry) in &self.entries {
            if (self.variant.type_filter() && self.key_types.get(&entry.key_type) == Some(&false))
                || (self.variant.auto_crafting()
                    && ((self.view == 1 && entry.stored <= 0)
                        || (self.view == 2 && !entry.craftable)))
            {
                continue;
            }
            let name = entry.key.name.to_lowercase();
            let namespace = namespace(&entry.key.resource);
            if alternatives.is_empty()
                || alternatives.iter().any(|terms| {
                    terms.iter().all(|&term| {
                        if let Some(wanted_mod) = term.strip_prefix('@') {
                            namespace.contains(wanted_mod)
                        } else if let Some(wanted_id) = term.strip_prefix('*') {
                            entry.key.resource.contains(wanted_id)
                        } else {
                            name.contains(term)
                        }
                    })
                })
            {
                names.insert(serial, name);
                self.visible.push(serial);
            }
        }
        self.visible.sort_unstable_by(|a, b| {
            let entry_a = &self.entries[a];
            let entry_b = &self.entries[b];
            let order = match self.sort {
                1 => {
                    let amount = |entry: &Entry| {
                        i128::from(entry.stored) * if entry.key.item.is_some() { 1000 } else { 1 }
                    };
                    amount(entry_a).cmp(&amount(entry_b))
                }
                2 => namespace(&entry_a.key.resource).cmp(namespace(&entry_b.key.resource)),
                _ => std::cmp::Ordering::Equal,
            }
            .then_with(|| names[a].cmp(&names[b]))
            .then_with(|| a.cmp(b));
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        self.scroll_row = self.scroll_row.min(self.max_scroll());
    }

    pub(super) fn resize(&mut self, gui_height: f32) {
        self.available_rows = ((gui_height - 166.0) / CELL).max(0.0) as usize;
        self.update_size();
    }

    fn update_size(&mut self) {
        self.rows = (self.available_rows * (self.size_mode + 1) / 4).max(2);
        self.scroll_row = self.scroll_row.min(self.max_scroll());
    }

    fn rows(&self) -> usize {
        self.rows.max(2)
    }

    pub(super) fn size(&self) -> (f32, f32) {
        (SIZE.0, SIZE.1 + (self.rows() - 2) as f32 * CELL)
    }

    pub(super) fn slot_position(&self, internal: usize) -> Option<(f32, f32)> {
        let height = self.size().1;
        let Some(index) = internal.checked_sub(300) else {
            return slot_at(height, internal);
        };
        let view_slots = self.variant.view_slots();
        if index < view_slots {
            return Some((VIEW_CELLS_X, 6.0 + index as f32 * CELL));
        }
        let index = index - view_slots;
        if self.toolbox && index < TOOLBOX_SLOTS {
            return Some((
                SIZE.0 - 20.0 + (index % 3) as f32 * CELL,
                self.toolbox_top(height) + 6.0 + (index / 3) as f32 * CELL,
            ));
        }
        let index = index - if self.toolbox { TOOLBOX_SLOTS } else { 0 };
        (index < self.variant.upgrades()).then_some((VIEW_CELLS_X, 6.0 + index as f32 * CELL))
    }

    fn toolbox_top(&self, height: f32) -> f32 {
        if self.variant == Variant::PortableItem {
            (height - 90.0).max(9.0 + self.variant.upgrades() as f32 * CELL)
        } else {
            height - 90.0
        }
    }

    fn max_scroll(&self) -> usize {
        self.visible
            .len()
            .div_ceil(COLUMNS)
            .saturating_sub(self.rows())
    }

    pub(super) fn visible_entries(&self) -> impl Iterator<Item = ((f32, f32), &Entry)> {
        self.visible
            .iter()
            .skip(self.scroll_row * COLUMNS)
            .take(if self.connected {
                self.rows() * COLUMNS
            } else {
                0
            })
            .enumerate()
            .map(|(index, serial)| (grid_at(index), &self.entries[serial]))
    }

    fn virtual_slot(&self, (x, y): (f32, f32)) -> Option<i64> {
        let x = x - GRID.0 + 1.0;
        let y = y - GRID.1 + 1.0;
        if x < 0.0 || y < 0.0 || x >= COLUMNS as f32 * CELL || y >= self.rows() as f32 * CELL {
            return None;
        }
        let col = (x / CELL) as usize;
        let row = (y / CELL) as usize;
        Some(if self.connected {
            self.visible
                .get((row + self.scroll_row) * COLUMNS + col)
                .copied()
                .unwrap_or(-1)
        } else {
            -1
        })
    }

    pub(super) fn search_focused(&self) -> bool {
        self.search_focus
    }

    pub(super) fn blur_search(&mut self) {
        self.search_focus = false;
    }

    pub(super) fn push_search(&mut self, input: &str) {
        let remaining = MAX_SEARCH.saturating_sub(self.search.chars().count());
        self.search
            .extend(input.chars().filter(|ch| !ch.is_control()).take(remaining));
        self.search_changed();
    }

    pub(super) fn backspace_search(&mut self) {
        self.search.pop();
        self.search_changed();
    }

    pub(super) fn clear_search(&mut self) {
        self.search.clear();
        self.search_changed();
    }

    fn search_changed(&mut self) {
        self.scroll_row = 0;
        self.refresh();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn click(
        &mut self,
        pos: (f32, f32),
        button: u8,
        shift: bool,
        space: bool,
        carried: bool,
        creative: bool,
        container_id: i32,
    ) -> Click {
        if in_rect(pos, SEARCH) && button <= 1 {
            self.search_focus = true;
            if button == 1 {
                self.clear_search();
            }
            return Click::Consumed;
        }
        self.blur_search();
        if self.type_filters_open {
            for (index, (&kind, &enabled)) in self.key_types.iter().enumerate() {
                if in_rect(pos, type_rect(index)) && button == 0 {
                    self.key_types.insert(kind, !enabled);
                    self.refresh();
                    let mut writer = Writer::new();
                    writer.varint(kind);
                    writer.bool(!enabled);
                    return Click::Send("ae2:select_key_type", writer.data);
                }
            }
            self.type_filters_open = false;
            return Click::Consumed;
        }
        if self.variant.auto_crafting() && in_rect(pos, CRAFTING_STATUS) && button == 0 {
            let mut writer = Writer::new();
            writer.bool(true);
            writer.string("ae2:craftingstatus");
            return Click::Send("ae2:switch_guis", writer.data);
        }
        if button <= 1 {
            let next = |index: usize, length: usize| {
                (index + if button == 0 { 1 } else { length - 1 }) % length
            };
            for index in 0..5 {
                if !self
                    .toolbar_rect(index)
                    .is_some_and(|rect| in_rect(pos, rect))
                {
                    continue;
                }
                let action = match index {
                    0 => {
                        self.sort = next(self.sort, SORTS.len());
                        send_config("sort_by", SORTS[self.sort])
                    }
                    1 => {
                        self.view = next(self.view, VIEWS.len());
                        send_config("view_mode", VIEWS[self.view])
                    }
                    2 => {
                        self.type_filters_open = !self.key_types.is_empty();
                        Click::Consumed
                    }
                    3 => {
                        self.descending = !self.descending;
                        send_config(
                            "sort_direction",
                            if self.descending {
                                "DESCENDING"
                            } else {
                                "ASCENDING"
                            },
                        )
                    }
                    _ => {
                        self.size_mode = next(self.size_mode, 4);
                        self.update_size();
                        Click::Consumed
                    }
                };
                self.refresh();
                return action;
            }
        }
        if self.on_scrollbar(pos) {
            if button == 0 {
                self.scrollbar_dragging = true;
                self.drag_scrollbar(pos.1);
            }
            return Click::Consumed;
        }
        let Some(serial) = self.virtual_slot(pos) else {
            return Click::Ignored;
        };
        if self.variant == Variant::PortableFluid && button == 1 {
            // The server owns fluid capabilities, including modded tanks.
            if carried {
                return self.empty_carried_fluid(shift, container_id);
            }
            return Click::Consumed;
        }
        let Some(action) = self.grid_action(serial, button, shift, space, carried, creative) else {
            return Click::Consumed;
        };
        send_interaction(container_id, serial, action)
    }

    fn grid_action(
        &self,
        serial: i64,
        button: u8,
        shift: bool,
        space: bool,
        carried: bool,
        creative: bool,
    ) -> Option<Action> {
        let Some(entry) = self.entries.get(&serial) else {
            if self.variant == Variant::PortableFluid {
                return None;
            }
            return match (button, shift, carried) {
                (0, false, true) => Some(Action::Pickup),
                (1, false, true) => Some(Action::Split),
                _ => None,
            };
        };
        if button == 0 && entry.key.item.is_none() {
            return Some(match (shift, carried) {
                (false, _) => Action::FillItem,
                (true, true) => Action::FillEntireItem,
                (true, false) => Action::FillEntireItemMoveToPlayer,
            });
        }
        if space && button <= 2 {
            return Some(Action::MoveRegion);
        }
        match (button, shift) {
            (0, false)
                if self.variant.auto_crafting()
                    && !carried
                    && (self.view == 2 || (entry.stored == 0 && entry.craftable)) =>
            {
                Some(Action::AutoCraft)
            }
            (0, false) => Some(Action::Pickup),
            (1, false) => Some(Action::Split),
            (0, true) => Some(Action::ShiftClick),
            (1, true) => Some(Action::PickupSingle),
            (2, _) if self.variant.auto_crafting() && entry.craftable => Some(Action::AutoCraft),
            (2, _) if creative => Some(Action::Duplicate),
            _ => None,
        }
    }

    pub(super) fn empty_carried_fluid(&self, shift: bool, container_id: i32) -> Click {
        send_interaction(
            container_id,
            -1,
            if shift {
                Action::EmptyEntireItem
            } else {
                Action::EmptyItem
            },
        )
    }

    fn on_scrollbar(&self, pos: (f32, f32)) -> bool {
        in_rect(
            pos,
            [SCROLL_X, GRID.1, 12.0, self.rows() as f32 * CELL - 2.0],
        )
    }

    pub(super) fn drag_scrollbar(&mut self, y: f32) -> bool {
        if !self.scrollbar_dragging {
            return false;
        }
        let track = self.rows() as f32 * CELL - 17.0;
        let progress = ((y - GRID.1 - 7.5) / track).clamp(0.0, 1.0);
        self.scroll_row = (progress * self.max_scroll() as f32).round() as usize;
        true
    }

    pub(super) fn release_scrollbar(&mut self) {
        self.scrollbar_dragging = false;
    }

    pub(super) fn wheel(
        &mut self,
        pos: (f32, f32),
        steps: i32,
        shift: bool,
        container_id: i32,
    ) -> Click {
        if let Some(serial) = self.virtual_slot(pos) {
            if shift && steps != 0 {
                let action = if steps > 0 {
                    Action::RollDown
                } else {
                    Action::RollUp
                };
                return send_interaction(container_id, serial, action);
            }
        } else if !self.on_scrollbar(pos) {
            return Click::Ignored;
        }
        self.scroll_row = self
            .scroll_row
            .saturating_add_signed(-(steps as isize) * (self.rows() / 6).max(1) as isize)
            .min(self.max_scroll());
        Click::Consumed
    }

    pub(super) fn draw_embedded(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
    ) {
        for index in 0..self.rows() * COLUMNS {
            let (x, y) = grid_at(index);
            recessed(batch, atlas, [ox + x - 1.0, oy + y - 1.0, CELL, CELL]);
        }
        recessed(
            batch,
            atlas,
            [
                ox + SCROLL_X - 1.0,
                oy + GRID.1 - 1.0,
                14.0,
                self.rows() as f32 * CELL,
            ],
        );
        self.draw_widgets(batch, atlas, (ox, oy));
        let start = batch.vertices.len();
        batch.text(atlas, title, ox + 8.0, oy + 6.0, TEXT_COLOR, false);
        batch.clip_since(start, ox + 8.0, oy, ox + SEARCH[0] - 1.0, oy + 17.0);
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
    ) {
        let (width, height) = self.size();
        let terminal = "ae2:guis/terminal";
        if atlas.sprites.contains_key(terminal) {
            texture(batch, atlas, terminal, [ox, oy], [0.0, 0.0, width, 17.0]);
            for row in 0..self.rows() {
                let source_y = if row == 0 {
                    17.0
                } else if row + 1 == self.rows() {
                    53.0
                } else {
                    35.0
                };
                texture(
                    batch,
                    atlas,
                    terminal,
                    [ox, oy + 17.0 + row as f32 * CELL],
                    [0.0, source_y, width, CELL],
                );
            }
            texture(
                batch,
                atlas,
                terminal,
                [ox, oy + height - 99.0],
                [0.0, 71.0, width, 99.0],
            );
        } else {
            raised(batch, atlas, [ox, oy, width, height]);
            for index in 0..self.rows() * COLUMNS {
                let (x, y) = grid_at(index);
                recessed(batch, atlas, [ox + x - 1.0, oy + y - 1.0, 18.0, 18.0]);
            }
            for index in 0..36 {
                if let Some((x, y)) = self.slot_position(index) {
                    recessed(batch, atlas, [ox + x - 1.0, oy + y - 1.0, 18.0, 18.0]);
                }
            }
            recessed(
                batch,
                atlas,
                [
                    ox + SCROLL_X - 1.0,
                    oy + GRID.1 - 1.0,
                    14.0,
                    self.rows() as f32 * CELL,
                ],
            );
        }
        if self.variant.base_slots() > 0 {
            raised(
                batch,
                atlas,
                [
                    ox + VIEW_CELLS_X - 2.0,
                    oy + 3.0,
                    20.0,
                    5.0 + self.variant.base_slots() as f32 * CELL,
                ],
            );
        }
        if self.toolbox {
            let target = [ox + width - 21.0, oy + self.toolbox_top(height)];
            if !texture(
                batch,
                atlas,
                "ae2:guis/extra_panels",
                target,
                [69.0, 62.0, 59.0, 66.0],
            ) {
                raised(batch, atlas, [target[0], target[1], 59.0, 66.0]);
            }
        }
        for index in 300..300 + self.slot_count() {
            if let Some((x, y)) = self.slot_position(index) {
                recessed(batch, atlas, [ox + x - 1.0, oy + y - 1.0, 18.0, 18.0]);
            }
        }
        self.draw_widgets(batch, atlas, (ox, oy));
        let title = if title.is_empty() { "Terminal" } else { title };
        let start = batch.vertices.len();
        batch.text(atlas, title, ox + 8.0, oy + 6.0, TEXT_COLOR, false);
        batch.clip_since(start, ox + 8.0, oy, ox + SEARCH[0] - 1.0, oy + 17.0);
        batch.text(
            atlas,
            "Inventory",
            ox + 8.0,
            oy + height - 95.0,
            TEXT_COLOR,
            false,
        );
    }

    fn draw_widgets(&self, batch: &mut HudBatch, atlas: &HudAtlas, (ox, oy): (f32, f32)) {
        let [x, y, w, h] = SEARCH;
        batch.fill(atlas, ox + x, oy + y, w, h, rgba(28, 28, 28, 255));
        batch.fill(
            atlas,
            ox + x + 1.0,
            oy + y + 1.0,
            w - 2.0,
            h - 2.0,
            rgba(0, 0, 0, 255),
        );
        let input_x = ox + x + 3.0;
        if self.search.is_empty() && !self.search_focus {
            batch.text(
                atlas,
                "Search...",
                input_x,
                oy + y + 2.0,
                rgba(144, 144, 144, 255),
                false,
            );
        } else {
            let advance = HudBatch::text_width(atlas, &self.search);
            let shift = (advance - w + 6.0).max(0.0);
            let start = batch.vertices.len();
            batch.text(
                atlas,
                &self.search,
                input_x - shift,
                oy + y + 2.0,
                u32::MAX,
                false,
            );
            if self.search_focus {
                batch.fill(
                    atlas,
                    input_x + advance - shift,
                    oy + y + 2.0,
                    1.0,
                    8.0,
                    u32::MAX,
                );
            }
            batch.clip_since(start, input_x, oy + y, ox + x + w - 2.0, oy + y + h);
        }

        let max_scroll = self.max_scroll();
        let thumb_top = if max_scroll == 0 {
            0.0
        } else {
            (self.rows() as f32 * CELL - 17.0) * self.scroll_row as f32 / max_scroll as f32
        };
        let thumb = [ox + SCROLL_X, oy + GRID.1 + thumb_top.round(), 12.0, 15.0];
        let sprite = if max_scroll == 0 {
            "ae2:gui/sprites/big_scroller_disabled"
        } else {
            "ae2:gui/sprites/big_scroller"
        };
        if let Some(rect) = atlas.sprites.get(sprite).copied() {
            batch.rect_uv(thumb[0], thumb[1], thumb[2], thumb[3], rect, u32::MAX);
        } else {
            raised(batch, atlas, thumb);
        }

        if self.variant.auto_crafting() {
            let [x, y, w, h] = CRAFTING_STATUS;
            raised(batch, atlas, [ox + x, oy + y, w, h]);
            icon(
                batch,
                atlas,
                [ox + x + 2.0, oy + y + 2.0],
                [48.0, 144.0],
                "C",
            );
            if let Some(jobs) = self.crafting_jobs.filter(|&jobs| jobs > 0) {
                batch.text(
                    atlas,
                    &jobs.to_string(),
                    ox + x + 11.0,
                    oy + y + 11.0,
                    u32::MAX,
                    true,
                );
            }
        }

        let icons = [
            (
                [[0.0, 64.0], [16.0, 64.0], [96.0, 64.0]][self.sort],
                ["A", "#", "@"][self.sort],
            ),
            (
                [[32.0, 16.0], [0.0, 16.0], [48.0, 16.0]][self.view],
                ["*", "S", "C"][self.view],
            ),
            ([160.0, 16.0], "F"),
            (
                [if self.descending { 16.0 } else { 0.0 }, 48.0],
                if self.descending { "v" } else { "^" },
            ),
            (
                [self.size_mode as f32 * 16.0, 208.0],
                ["I", "II", "III", "IV"][self.size_mode],
            ),
        ];
        for (index, (source, fallback)) in icons.into_iter().enumerate() {
            let Some([x, y, w, h]) = self.toolbar_rect(index) else {
                continue;
            };
            raised(batch, atlas, [ox + x, oy + y, w, h]);
            icon(batch, atlas, [ox + x + 1.0, oy + y + 1.0], source, fallback);
        }
    }

    pub(super) fn draw_overlay(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        relative: (f32, f32),
    ) {
        if !self.connected {
            let [x, y, w, h] = [
                ox + GRID.0 - 1.0,
                oy + GRID.1 - 1.0,
                COLUMNS as f32 * CELL,
                self.rows() as f32 * CELL,
            ];
            batch.fill(atlas, x, y, w, h, rgba(0, 0, 0, 63));
            if let Some(description) = &self.connection_status {
                let width = HudBatch::text_width(atlas, description);
                batch.text(
                    atlas,
                    description,
                    x + (w - width) / 2.0,
                    y + h / 2.0 - 4.0,
                    rgba(170, 0, 0, 255),
                    false,
                );
            }
        }
        for ((x, y), entry) in self.visible_entries() {
            let (x, y) = (ox + x, oy + y);
            if entry.key.item.is_none() {
                draw_fluid(batch, atlas, &entry.key.resource, x, y);
            }
            if entry.craftable && (self.view == 2 || entry.stored <= 0) {
                stack_label(batch, atlas, "+", x, y);
            } else {
                let label = format_count(entry.stored, entry.key.item.is_none());
                stack_label(batch, atlas, &label, x, y);
                if entry.craftable {
                    stack_label(batch, atlas, "+", x - 11.0, y - 11.0);
                }
            }
        }
        if self.type_filters_open {
            for (index, (&kind, &enabled)) in self.key_types.iter().enumerate() {
                let [x, y, w, h] = type_rect(index);
                raised(batch, atlas, [ox + x, oy + y, w, h]);
                let state = if enabled { "[x]" } else { "[ ]" };
                let kind = self
                    .entries
                    .values()
                    .find(|entry| entry.key_type == kind)
                    .map_or_else(
                        || match kind {
                            0 => "Items".into(),
                            1 => "Fluids".into(),
                            _ => format!("Type {kind}"),
                        },
                        |entry| {
                            if entry.key.item.is_some() {
                                "Items".into()
                            } else {
                                "Fluids".into()
                            }
                        },
                    );
                batch.text(
                    atlas,
                    &format!("{state} {kind}"),
                    ox + x + 3.0,
                    oy + y + 4.0,
                    TEXT_COLOR,
                    false,
                );
            }
            return;
        }
        let cursor = (ox + relative.0, oy + relative.1);
        if let Some(entry) = self
            .virtual_slot(relative)
            .and_then(|serial| self.entries.get(&serial))
        {
            let mut lines = vec![entry.key.name.clone()];
            let fluid = entry.key.item.is_none();
            if entry.stored > 0 {
                lines.push(format!("Stored: {}", full_amount(entry.stored, fluid)));
            }
            if entry.requestable > 0 {
                lines.push(format!(
                    "Requestable: {}",
                    full_amount(entry.requestable, fluid)
                ));
            }
            if entry.craftable {
                lines.push("Craftable".into());
            }
            tooltip(batch, atlas, cursor, &lines);
        } else if self.variant.auto_crafting() && in_rect(relative, CRAFTING_STATUS) {
            tooltip(batch, atlas, cursor, &["Crafting Status".into()]);
        } else {
            let labels = [
                "Sort by",
                "View",
                "Configure visible types",
                "Sort direction",
                "Terminal size",
            ];
            if let Some(label) = labels.iter().enumerate().find_map(|(index, label)| {
                self.toolbar_rect(index)
                    .filter(|&rect| in_rect(relative, rect))
                    .map(|_| label)
            }) {
                tooltip(batch, atlas, cursor, &[(*label).into()]);
            }
        }
    }
}

const TEXT_COLOR: u32 = 0xff404040;

fn raised(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4]) {
    batch.fill(atlas, x, y, w, h, 0xff3e3e3e);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 0xffeeeeee);
    batch.fill(atlas, x + 2.0, y + 2.0, w - 3.0, h - 3.0, 0xffbcbcbc);
}

fn recessed(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: [f32; 4]) {
    batch.fill(atlas, x, y, w, h, 0xffeeeeee);
    batch.fill(atlas, x, y, w - 1.0, h - 1.0, 0xff575757);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 0xff929292);
}

fn texture(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    sprite: &str,
    [x, y]: [f32; 2],
    [sx, sy, width, height]: [f32; 4],
) -> bool {
    let Some(mut rect) = atlas.sprites.get(sprite).copied() else {
        return false;
    };
    let du = (rect.u1 - rect.u0) / rect.w as f32;
    let dv = (rect.v1 - rect.v0) / rect.h as f32;
    rect.u0 += sx * du;
    rect.v0 += sy * dv;
    rect.u1 = rect.u0 + width * du;
    rect.v1 = rect.v0 + height * dv;
    batch.rect_uv(x, y, width, height, rect, u32::MAX);
    true
}

fn icon(batch: &mut HudBatch, atlas: &HudAtlas, pos: [f32; 2], [sx, sy]: [f32; 2], fallback: &str) {
    if !texture(batch, atlas, "ae2:guis/states", pos, [sx, sy, 16.0, 16.0]) {
        let width = HudBatch::text_width(atlas, fallback);
        batch.text(
            atlas,
            fallback,
            pos[0] + (16.0 - width) / 2.0,
            pos[1] + 4.0,
            TEXT_COLOR,
            false,
        );
    }
}

fn draw_fluid(batch: &mut HudBatch, atlas: &HudAtlas, resource: &str, x: f32, y: f32) {
    let (domain, path) = resource.split_once(':').unwrap_or(("minecraft", resource));
    let sprite = if domain == "minecraft" {
        format!("block/{path}_still")
    } else {
        format!("{domain}:block/{path}_still")
    };
    let color = match resource {
        "minecraft:water" => rgba(63, 118, 228, 255),
        "minecraft:lava" => rgba(240, 97, 16, 255),
        _ => rgba(64, 139, 168, 255),
    };
    if let Some(rect) = atlas.sprites.get(&sprite).copied() {
        let tint = if resource == "minecraft:water" {
            color
        } else {
            u32::MAX
        };
        batch.rect_uv(x, y, 16.0, 16.0, rect, tint);
    } else {
        batch.fill(atlas, x + 1.0, y + 1.0, 14.0, 14.0, color);
    }
}

fn stack_label(batch: &mut HudBatch, atlas: &HudAtlas, label: &str, x: f32, y: f32) {
    let start = batch.vertices.len();
    let (right, top) = (x + 16.0, y + 11.0);
    let width = HudBatch::text_width(atlas, label);
    batch.text(atlas, label, right - width, top, u32::MAX, true);
    batch.scale_since(start, right, top, 0.5, 0.5);
}

pub(super) fn format_count(amount: i64, fluid: bool) -> String {
    let factor = if fluid { 1000 } else { 1 };
    let base = amount / factor;
    for (threshold, suffix) in [(1_000_000_000, "G"), (1_000_000, "M"), (1000, "K")] {
        if base >= threshold {
            return format!("{}{suffix}", base / threshold);
        }
    }
    if fluid && base == 0 && amount > 0 {
        format!("{amount}m")
    } else {
        base.to_string()
    }
}

fn full_amount(amount: i64, fluid: bool) -> String {
    if fluid {
        format!("{amount} mB")
    } else {
        amount.to_string()
    }
}

fn tooltip(batch: &mut HudBatch, atlas: &HudAtlas, (x, y): (f32, f32), lines: &[String]) {
    let width = lines
        .iter()
        .map(|line| HudBatch::text_width(atlas, line))
        .fold(0.0, f32::max);
    let height = lines.len() as f32 * 10.0 + 5.0;
    let x = (x + 12.0).min(batch.width - width - 8.0).max(2.0);
    let y = (y - 12.0).clamp(2.0, (batch.height - height - 2.0).max(2.0));
    batch.fill(atlas, x, y, width + 8.0, height, rgba(59, 21, 95, 255));
    batch.fill(
        atlas,
        x + 1.0,
        y + 1.0,
        width + 6.0,
        height - 2.0,
        rgba(19, 5, 28, 245),
    );
    for (index, line) in lines.iter().enumerate() {
        let color = if index == 0 { u32::MAX } else { 0xffbcbcbc };
        batch.text(
            atlas,
            line,
            x + 4.0,
            y + 3.0 + index as f32 * 10.0,
            color,
            true,
        );
    }
}

fn trailing(reader: &Reader<'_>) -> Result<()> {
    if reader.remaining() != 0 {
        return Err(Error::new("trailing bytes in AE2 terminal payload"));
    }
    Ok(())
}

/// AE2 `DataSynchronization` ends the field stream with `writeVarInt(-1)`, while the reading loop
/// stops at the first `readShort() == -1`: the last three bytes of that varint follow the short.
pub(super) fn gui_sync_end(fields: &mut Reader<'_>) -> Result<()> {
    if fields.remaining() == 3 && fields.bytes(3)? != [0xff_u8, 0xff, 0x0f].as_slice() {
        return Err(Error::new("malformed AE2 gui sync terminator"));
    }
    trailing(fields)
}

fn namespace(resource: &str) -> &str {
    resource
        .split_once(':')
        .map_or("minecraft", |(namespace, _)| namespace)
}

fn toolbar_rect(index: usize) -> [f32; 4] {
    [
        TOOLBAR_X,
        TOOLBAR_TOP + index as f32 * TOOLBAR_STEP,
        18.0,
        18.0,
    ]
}

fn type_rect(index: usize) -> [f32; 4] {
    [-98.0, 38.0 + index as f32 * 16.0, 78.0, 16.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal_key(_: i32, reader: &mut Reader<'_>) -> Result<Key> {
        let name = reader.string(64)?;
        Ok(Key {
            resource: format!("minecraft:{name}"),
            name,
            item: Some(Stack::new(1, 1)),
        })
    }

    fn apply(state: &mut State, data: &[u8]) -> Result<bool> {
        state.apply_payload(4, "ae2:me_inventory_update", data, terminal_key)
    }

    #[test]
    fn updates_match_container_and_keep_the_previous_key_for_serial_only_updates() {
        let mut state = State::default();
        assert!(!state.diagnostics().link_received);
        assert!(!state.diagnostics().inventory_received);
        state
            .apply_payload(4, "ae2:set_link_status", &[1, 0], terminal_key)
            .unwrap();
        let mut full = Writer::new();
        full.varint(4);
        full.bool(true);
        full.varint(1);
        full.varlong(301);
        full.bool(true);
        full.varint(0);
        full.string("stone");
        full.varlong(2048);
        full.varlong(0);
        full.bool(false);
        assert!(apply(&mut state, &full.data).unwrap());
        assert!(state.diagnostics().connected);
        assert!(state.diagnostics().link_received);
        assert!(state.diagnostics().inventory_received);
        assert_eq!(state.diagnostics().cached_entries, 1);

        assert!(!apply(&mut state, &[9]).unwrap());
        assert!(apply(&mut state, &[4, 1, 1, 0, 0]).is_err());
        assert_eq!(state.visible_entries().next().unwrap().1.stored, 2048);
        assert!(apply(&mut state, &[4, 0, 1, 173, 2, 0, 1, 0, 1]).unwrap());
        let (_, entry) = state.visible_entries().next().unwrap();
        assert_eq!(entry.key.name, "stone");
        assert_eq!(entry.stored, 1);
        assert!(entry.craftable);
        assert!(apply(&mut state, &[4, 0, 1, 173, 2, 0, 0, 0, 0]).unwrap());
        assert!(state.visible_entries().next().is_none());
    }

    #[test]
    fn virtual_click_emits_the_exact_java_layout() {
        let mut state = State::default();
        let pickup = state.click((8.0, 18.0), 0, false, false, true, false, 4);
        let Click::Send(channel, bytes) = pickup else {
            panic!("empty grid cell must deposit the held stack");
        };
        assert_eq!(channel, "ae2:me_interaction");
        assert_eq!(
            bytes,
            [
                0, 0, 0, 4, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1, 0
            ]
        );
    }

    #[test]
    fn chest_keeps_basic_cell_contents_visible_regardless_of_host_type_filter() {
        let mut state = State::new(Variant::Chest, &[], None);
        state.connected = true;
        state.key_types.insert(0, false);
        state.apply_entry(Update {
            serial: 1,
            key: Some((
                0,
                Key {
                    name: "Stone".into(),
                    resource: "minecraft:stone".into(),
                    item: Some(Stack::new(1, 1)),
                },
            )),
            stored: 1,
            requestable: 0,
            craftable: false,
        });
        state.refresh();
        assert_eq!(state.visible_entries().count(), 1);
        assert!(state.toolbar_rect(2).is_none());
    }

    #[test]
    fn portable_item_cell_shows_stored_items_and_uses_inventory_actions() {
        let mut state = State::new(Variant::PortableItem, &[], None);
        state.connected = true;
        state.view = 2;
        state.key_types.insert(0, false);
        state.apply_entry(Update {
            serial: 31,
            key: Some((
                0,
                Key {
                    name: "Stone".into(),
                    resource: "minecraft:stone".into(),
                    item: Some(Stack::new(1, 1)),
                },
            )),
            stored: 64,
            requestable: 0,
            craftable: false,
        });
        state.refresh();
        assert_eq!(state.visible_entries().next().unwrap().1.stored, 64);
        assert!(state.toolbar_rect(1).is_none());
        assert!(state.toolbar_rect(2).is_none());
        assert_eq!(state.toolbar_rect(3), Some(toolbar_rect(1)));
        assert!(matches!(
            state.click((172.0, 0.0), 0, false, false, false, false, 7),
            Click::Ignored
        ));
        assert_interaction(state.click(GRID, 1, false, false, false, false, 7), 31, 1);
        assert_interaction(
            state.click((GRID.0 + CELL, GRID.1), 0, false, false, true, false, 7),
            -1,
            0,
        );
    }

    #[test]
    fn portable_item_cell_keeps_fourth_upgrade_clear_of_toolbox_at_minimum_height() {
        let state = State::new(Variant::PortableItem, &[], Some(4));
        assert_eq!(state.size().1, SIZE.1);
        let (_, tool_y) = state.slot_position(300).unwrap();
        let (_, upgrade_y) = state.slot_position(300 + TOOLBOX_SLOTS + 3).unwrap();
        assert!(upgrade_y + CELL <= tool_y);
    }

    #[test]
    fn portable_fluid_cell_fills_and_empties_containers_using_server_actions() {
        let mut state = State::new(Variant::PortableFluid, &[], None);
        state.connected = true;
        state.apply_entry(Update {
            serial: 45,
            key: Some((
                1,
                Key {
                    name: "Water".into(),
                    resource: "minecraft:water".into(),
                    item: None,
                },
            )),
            stored: 2000,
            requestable: 0,
            craftable: false,
        });
        state.refresh();
        assert_eq!(state.visible_entries().next().unwrap().1.stored, 2000);
        assert_interaction(state.click(GRID, 0, false, false, true, false, 7), 45, 8);
        assert_interaction(state.click(GRID, 0, true, false, false, false, 7), 45, 11);
        assert_interaction(state.click(GRID, 0, true, false, true, false, 7), 45, 10);
        assert_interaction(state.click(GRID, 1, false, false, true, false, 7), -1, 12);
        let empty = (GRID.0 + CELL, GRID.1);
        assert_interaction(state.click(empty, 1, true, false, true, false, 7), -1, 13);
        assert!(matches!(
            state.click(empty, 0, false, false, true, false, 7),
            Click::Consumed
        ));
    }

    fn assert_interaction(click: Click, serial: i64, action: i32) {
        let Click::Send(INTERACTION, bytes) = click else {
            panic!("expected an AE2 storage interaction");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.i32().unwrap(), 7);
        assert_eq!(reader.varlong().unwrap(), serial);
        assert_eq!(reader.varint().unwrap(), action);
        assert_eq!(reader.remaining(), 0);
    }
}
