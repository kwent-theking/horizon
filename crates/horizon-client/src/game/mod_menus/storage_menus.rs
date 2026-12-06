//! Storage-mod menus: Tom's Simple Storage (8), Ars Nouveau Storage Lectern (1),
//! and Occultism Storage & Satchels (10).

use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, pack_block_pos, unpack_block_pos},
    item::{Stack, decode_slot_767},
};
use horizon_world::nbt::Tag;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use winit::keyboard::KeyCode;

pub(super) const TOMS_DATA_CHANNEL: &str = "toms_storage:data";
pub(super) const ARS_STORAGE_S2C_CHANNEL: &str = "ars_nouveau:server_to_client_storage";
pub(super) const ARS_UPDATE_STORAGE_CHANNEL: &str = "ars_nouveau:update_storage_packet";
pub(super) const ARS_TERMINAL_SETTINGS_CHANNEL: &str = "ars_nouveau:terminal_settings";
pub(super) const OCCULTISM_UPDATE_STACKS_CHANNEL: &str = "occultism:update_stacks";
pub(super) const OCCULTISM_LINKED_MACHINES_CHANNEL: &str = "occultism:update_linked_machines";
pub(super) const OCCULTISM_MOUSE_HELD_CHANNEL: &str = "occultism:update_mouse_held_item";

const ARS_SEARCH_CHANNEL: &str = "ars_nouveau:storage_search_packet";
const ARS_SLOT_CLICK_CHANNEL: &str = "ars_nouveau:storage_slot_click";
const OCCULTISM_REQUEST_STACKS_CHANNEL: &str = "occultism:request_stacks";
const OCCULTISM_TAKE_ITEM_CHANNEL: &str = "occultism:take_item";
const OCCULTISM_INSERT_ITEM_CHANNEL: &str = "occultism:insert_mouse_held_item";
const MAX_OCCULTISM_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
const CATALOG_CELL: f32 = 18.0;
const OCCULTISM_REQUEST_ORDER_CHANNEL: &str = "occultism:request_order";
const OCCULTISM_CLEAR_CRAFTING_CHANNEL: &str = "occultism:clear_crafting_matrix";
const OCCULTISM_FILTER_MODE_CHANNEL: &str = "occultism:set_filter_mode";
const OCCULTISM_TAG_FILTER_CHANNEL: &str = "occultism:set_tag_filter_text";
/// LevelEmitterScreen amount buttons: (x, y, width, amount, shift amount).
const TOMS_LEVEL_AMOUNTS: [(f32, f32, f32, i32, i32); 8] = [
    (20.0, 0.0, 20.0, 1, 1),
    (45.0, 0.0, 25.0, 10, 16),
    (75.0, 0.0, 30.0, 100, 32),
    (110.0, 0.0, 35.0, 1000, 64),
    (20.0, 40.0, 20.0, -1, -1),
    (45.0, 40.0, 25.0, -10, -16),
    (75.0, 40.0, 30.0, -100, -32),
    (110.0, 40.0, 35.0, -1000, -64),
];
/// FilingCabinetScreen: (512 client slots + 8) / 9 rows minus the 5 visible rows.
const TOMS_FILING_MAX_ROW: i32 = 52;
/// LevelEmitterScreen.init: textF.setMaxLength(100), counted in UTF-16 units.
const TOMS_LEVEL_TEXT_LIMIT: usize = 100;

pub(super) const IDS: [&str; 19] = [
    "toms_storage:storage_terminal",
    "toms_storage:crafting_terminal",
    "toms_storage:level_emitter",
    "toms_storage:inventory_link",
    "toms_storage:item_filter",
    "toms_storage:tag_item_filter",
    "toms_storage:inventory_configurator",
    "toms_storage:filing_cabinet",
    "ars_nouveau:storage_lectern",
    "occultism:storage_controller",
    "occultism:stable_wormhole",
    "occultism:storage_remote",
    "occultism:spirit",
    "occultism:spirit_transporter",
    "occultism:otherworld_miner",
    "occultism:otherworld_butcher",
    "occultism:satchel",
    "occultism:ritual_satchel_t1",
    "occultism:ritual_satchel_t2",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    TomsStorageTerminal,
    TomsCraftingTerminal,
    TomsLevelEmitter,
    TomsInventoryLink,
    TomsItemFilter,
    TomsTagItemFilter,
    TomsInventoryConfigurator,
    TomsFilingCabinet,
    ArsStorageLectern,
    OccStorageController,
    OccStableWormhole,
    OccStorageRemote,
    OccSpirit,
    OccSpiritTransporter,
    OccOtherworldMiner,
    OccOtherworldButcher,
    OccSatchel,
    OccRitualSatchelT1,
    OccRitualSatchelT2,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "toms_storage:storage_terminal" => Self::TomsStorageTerminal,
            "toms_storage:crafting_terminal" => Self::TomsCraftingTerminal,
            "toms_storage:level_emitter" => Self::TomsLevelEmitter,
            "toms_storage:inventory_link" => Self::TomsInventoryLink,
            "toms_storage:item_filter" => Self::TomsItemFilter,
            "toms_storage:tag_item_filter" => Self::TomsTagItemFilter,
            "toms_storage:inventory_configurator" => Self::TomsInventoryConfigurator,
            "toms_storage:filing_cabinet" => Self::TomsFilingCabinet,
            "ars_nouveau:storage_lectern" => Self::ArsStorageLectern,
            "occultism:storage_controller" => Self::OccStorageController,
            "occultism:stable_wormhole" => Self::OccStableWormhole,
            "occultism:storage_remote" => Self::OccStorageRemote,
            "occultism:spirit" => Self::OccSpirit,
            "occultism:spirit_transporter" => Self::OccSpiritTransporter,
            "occultism:otherworld_miner" => Self::OccOtherworldMiner,
            "occultism:otherworld_butcher" => Self::OccOtherworldButcher,
            "occultism:satchel" => Self::OccSatchel,
            "occultism:ritual_satchel_t1" => Self::OccRitualSatchelT1,
            "occultism:ritual_satchel_t2" => Self::OccRitualSatchelT2,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::TomsStorageTerminal => "toms_storage:storage_terminal",
            Self::TomsCraftingTerminal => "toms_storage:crafting_terminal",
            Self::TomsLevelEmitter => "toms_storage:level_emitter",
            Self::TomsInventoryLink => "toms_storage:inventory_link",
            Self::TomsItemFilter => "toms_storage:item_filter",
            Self::TomsTagItemFilter => "toms_storage:tag_item_filter",
            Self::TomsInventoryConfigurator => "toms_storage:inventory_configurator",
            Self::TomsFilingCabinet => "toms_storage:filing_cabinet",
            Self::ArsStorageLectern => "ars_nouveau:storage_lectern",
            Self::OccStorageController => "occultism:storage_controller",
            Self::OccStableWormhole => "occultism:stable_wormhole",
            Self::OccStorageRemote => "occultism:storage_remote",
            Self::OccSpirit => "occultism:spirit",
            Self::OccSpiritTransporter => "occultism:spirit_transporter",
            Self::OccOtherworldMiner => "occultism:otherworld_miner",
            Self::OccOtherworldButcher => "occultism:otherworld_butcher",
            Self::OccSatchel => "occultism:satchel",
            Self::OccRitualSatchelT1 => "occultism:ritual_satchel_t1",
            Self::OccRitualSatchelT2 => "occultism:ritual_satchel_t2",
        }
    }

    pub(super) fn own_slots(self) -> usize {
        match self {
            Self::TomsStorageTerminal | Self::TomsInventoryLink => 0,
            Self::TomsCraftingTerminal | Self::ArsStorageLectern | Self::OccOtherworldMiner => 10,
            Self::TomsLevelEmitter | Self::TomsTagItemFilter | Self::TomsInventoryConfigurator => 1,
            Self::TomsItemFilter => 9,
            Self::TomsFilingCabinet => 45,
            Self::OccStorageController | Self::OccStableWormhole | Self::OccStorageRemote => 11,
            Self::OccSpirit => 1,
            Self::OccSpiritTransporter => 15,
            Self::OccOtherworldButcher => 28,
            Self::OccSatchel => 117,
            Self::OccRitualSatchelT1 | Self::OccRitualSatchelT2 => 36,
        }
    }

    pub(super) fn has_player_inv(self) -> bool {
        !matches!(self, Self::TomsInventoryLink)
    }

    pub(super) fn has_offhand(self) -> bool {
        matches!(self, Self::TomsStorageTerminal | Self::TomsCraftingTerminal)
    }

    fn player_before_own(self) -> bool {
        matches!(self, Self::OccSpirit | Self::OccSpiritTransporter)
    }

    fn occultism_terminal(self) -> bool {
        matches!(
            self,
            Self::OccStorageController | Self::OccStableWormhole | Self::OccStorageRemote
        )
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::TomsStorageTerminal => (310.0, 202.0),
            Self::TomsCraftingTerminal => (310.0, 256.0),
            Self::TomsFilingCabinet => (250.0, 204.0),
            Self::TomsInventoryLink
            | Self::TomsInventoryConfigurator
            | Self::TomsItemFilter
            | Self::TomsTagItemFilter
            | Self::TomsLevelEmitter => (278.0, 166.0),
            Self::ArsStorageLectern => (310.0, 244.0),
            Self::OccStorageController | Self::OccStableWormhole | Self::OccStorageRemote => {
                (332.0, 270.0)
            }
            Self::OccSpiritTransporter => (176.0, 222.0),
            Self::OccOtherworldButcher => (176.0, 192.0),
            Self::OccSatchel => (247.0, 256.0),
            _ => (176.0, 166.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
    SendPair([(&'static str, Vec<u8>); 2]),
    Button(i32),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CatalogKey {
    Toms(i32),
    // The 1.21.1 stack key, including components. Item clicks echo these bytes.
    Item(Vec<u8>),
}

#[derive(Clone, Debug)]
struct CatalogEntry {
    stack: Stack,
    count: i64,
    name: String,
    search_name: String,
    used_slots: i32,
}

impl CatalogEntry {
    fn new(mut stack: Stack, count: i64, name: &mut impl FnMut(&Stack) -> String) -> Self {
        stack.count = 1;
        let name = name(&stack);
        let search_name = name.to_lowercase();
        Self {
            stack,
            count,
            name,
            search_name,
            used_slots: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct CatalogLayout {
    x: f32,
    y: f32,
    columns: usize,
    rows: usize,
}

impl CatalogLayout {
    fn area(self) -> [f32; 4] {
        [
            self.x,
            self.y,
            self.columns as f32 * CATALOG_CELL - 2.0,
            self.rows as f32 * CATALOG_CELL - 2.0,
        ]
    }

    fn position(self, index: usize) -> (f32, f32) {
        (
            self.x + (index % self.columns) as f32 * CATALOG_CELL,
            self.y + (index / self.columns) as f32 * CATALOG_CELL,
        )
    }

    fn scrollbar(self) -> [f32; 4] {
        let [x, y, width, height] = self.area();
        [x + width + 3.0, y, 6.0, height]
    }

    fn index(self, point: (f32, f32)) -> usize {
        let column = ((point.0 - self.x) / CATALOG_CELL) as usize;
        let row = ((point.1 - self.y) / CATALOG_CELL) as usize;
        row * self.columns + column
    }
}

#[derive(Clone, Debug, Default)]
struct TerminalSettings {
    control: i32,
    reverse: bool,
    sort: i32,
    search: i32,
    expanded: bool,
}

impl TerminalSettings {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let settings = Self {
            control: reader.i32()?,
            reverse: reader.bool()?,
            sort: reader.i32()?,
            search: reader.i32()?,
            expanded: reader.bool()?,
        };
        if !(0..=1).contains(&settings.control)
            || !(0..=1).contains(&settings.sort)
            || !(0..=1).contains(&settings.search)
        {
            return Err(Error::new("invalid Ars terminal settings"));
        }
        Ok(settings)
    }

    fn write(&self, writer: &mut Writer) {
        writer.i32(self.control);
        writer.bool(self.reverse);
        writer.i32(self.sort);
        writer.i32(self.search);
        writer.bool(self.expanded);
    }
}

#[derive(Clone, Debug)]
struct Machine {
    extract: Option<(i64, String)>,
    insert: Option<(i64, String)>,
    extract_id: Option<String>,
    insert_id: Option<String>,
    extract_loaded: bool,
    insert_loaded: bool,
    extract_side: i32,
    insert_side: i32,
    name: String,
}

fn read_global_pos(reader: &mut Reader<'_>) -> Result<Option<(i64, String)>> {
    if reader.bool()? {
        Ok(Some((reader.i64()?, reader.string(32767)?)))
    } else {
        Ok(None)
    }
}

fn read_machine(reader: &mut Reader<'_>) -> Result<Machine> {
    let extract = read_global_pos(reader)?;
    let extract_id = if reader.bool()? {
        Some(reader.string(32767)?)
    } else {
        None
    };
    let extract_loaded = reader.bool()?;
    let extract_side = reader.varint()?;
    let insert = read_global_pos(reader)?;
    let insert_id = if reader.bool()? {
        Some(reader.string(32767)?)
    } else {
        None
    };
    let insert_loaded = reader.bool()?;
    let insert_side = reader.varint()?;
    let name = reader.string(32767)?;
    if !(0..6).contains(&extract_side) || !(0..6).contains(&insert_side) {
        return Err(Error::new("invalid Occultism machine facing"));
    }
    Ok(Machine {
        extract,
        insert,
        extract_id,
        insert_id,
        extract_loaded,
        insert_loaded,
        extract_side,
        insert_side,
        name,
    })
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    pos: Option<[i32; 3]>,
    entity_id: Option<i32>,
    locked_player_slot: Option<usize>,
    data: Vec<i32>,
    search: String,
    focused: bool,
    blacklist: bool,
    toms_sort_metadata: BTreeMap<i32, (String, Option<String>, Option<i32>)>,
    toms_sort_generation: u64,
    scroll_row: i32,
    filing_progress: f32,
    storage_tabs: Vec<String>,
    selected_tab: Option<String>,
    link_channels: Vec<Tag>,
    selected_link: Option<Tag>,
    link_row: usize,
    new_link_public: bool,
    settings: TerminalSettings,
    tab_row: usize,
    autocrafting: bool,
    machines: Vec<Machine>,
    order_context: Option<(String, Vec<u8>)>,
    linked_controller: Option<([i32; 3], String)>,
    remote_host_slot: Option<usize>,
    stored_total: i64,
    used_types: i32,
    catalog: BTreeMap<CatalogKey, CatalogEntry>,
    catalog_row: usize,
    matching_catalog_count: usize,
    cursor_update: Option<Option<Stack>>,
}

impl State {
    pub(super) fn context_target(&self) -> Option<[i32; 3]> {
        self.pos
    }

    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut pos = None;
        let mut entity_id = None;
        let mut locked_player_slot = None;
        let mut remote_host_slot = None;

        match variant {
            Variant::TomsStorageTerminal
            | Variant::TomsCraftingTerminal
            | Variant::TomsLevelEmitter
            | Variant::TomsInventoryLink
            | Variant::TomsItemFilter
            | Variant::TomsTagItemFilter
            | Variant::TomsInventoryConfigurator
            | Variant::TomsFilingCabinet
            | Variant::ArsStorageLectern => {
                if !extra.is_empty() {
                    return Err(Error::new("unexpected extra bytes on storage menu"));
                }
            }
            Variant::OccStorageController if extra.is_empty() => {}
            Variant::OccStorageController
            | Variant::OccStableWormhole
            | Variant::OccOtherworldMiner
            | Variant::OccOtherworldButcher => {
                pos = Some(unpack_block_pos(r.i64()?));
                if r.remaining() != 0 {
                    return Err(Error::new("trailing Occultism BlockPos menu data"));
                }
            }
            Variant::OccStorageRemote => {
                let selected = r.varint()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing storage_remote extra data"));
                }
                match selected {
                    0..=35 => {
                        let slot = selected as usize;
                        remote_host_slot = Some(slot);
                        locked_player_slot = Some(slot);
                    }
                    40 => remote_host_slot = Some(504),
                    // -1 denotes the equipped Curios remote.
                    _ => {}
                }
            }
            Variant::OccSpirit | Variant::OccSpiritTransporter => {
                if !extra.is_empty() {
                    entity_id = Some(r.i32()?);
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing Occultism spirit entity extra data"));
                    }
                }
            }
            Variant::OccSatchel | Variant::OccRitualSatchelT1 | Variant::OccRitualSatchelT2 => {
                // The server tracks this stack by slot and UUID; player slots are ordinary Slots.
                let _selected = r.varint()?;
                let _uuid = r.uuid()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing Occultism satchel extra data"));
                }
            }
        }

        Ok(Self {
            variant,
            pos,
            entity_id,
            locked_player_slot,
            data: vec![0; 8],
            search: String::new(),
            focused: false,
            blacklist: false,
            toms_sort_metadata: BTreeMap::new(),
            toms_sort_generation: 0,
            scroll_row: 0,
            filing_progress: 0.0,
            storage_tabs: Vec::new(),
            selected_tab: None,
            link_channels: Vec::new(),
            selected_link: None,
            link_row: 0,
            new_link_public: false,
            settings: TerminalSettings::default(),
            tab_row: 0,
            autocrafting: false,
            machines: Vec::new(),
            order_context: None,
            linked_controller: None,
            remote_host_slot,
            stored_total: 0,
            used_types: 0,
            catalog: BTreeMap::new(),
            catalog_row: 0,
            matching_catalog_count: 0,
            cursor_update: None,
        })
    }

    pub(super) fn slot_count(&self) -> usize {
        self.variant.own_slots()
    }

    pub(super) fn hides_inventory(&self) -> bool {
        !self.variant.has_player_inv()
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.variant.own_slots()
            + if self.variant.has_player_inv() { 36 } else { 0 }
            + usize::from(self.variant.has_offhand())
    }

    pub(super) fn filter_slots(&self, slots: &mut Vec<usize>) {
        if self.variant.has_offhand() && !slots.contains(&504) {
            slots.push(504);
        }
    }

    pub(super) fn slot_locked(&self, internal: usize) -> bool {
        self.locked_player_slot == Some(internal)
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        let own = self.variant.own_slots();
        if !self.variant.has_player_inv() {
            return None;
        }
        if self.variant.player_before_own() {
            if wire < 27 {
                Some(9 + wire)
            } else if wire < 36 {
                Some(wire - 27)
            } else {
                let o = wire - 36;
                (o < own).then_some(300 + o)
            }
        } else if wire < own {
            Some(300 + wire)
        } else {
            let p = wire - own;
            match p {
                0..27 => Some(9 + p),
                27..36 => Some(p - 27),
                36 if self.variant.has_offhand() => Some(504),
                _ => None,
            }
        }
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        if let Ok(idx) = usize::try_from(index)
            && idx < 32
        {
            if idx >= self.data.len() {
                self.data.resize(idx + 1, 0);
            }
            self.data[idx] = value;
            if self.variant == Variant::TomsLevelEmitter && idx <= 1 && !self.focused {
                self.search = self.toms_level_count().to_string();
            }
            if self.toms_terminal() && idx <= 2 {
                self.refresh_catalog_view();
            }
        }
    }

    fn toms_level_count(&self) -> i32 {
        (self.data[0] & 0xFFFF) | ((self.data[1] & 0xFFFF) << 16)
    }

    fn set_toms_level_count(&mut self, count: i32) {
        self.data[0] = count & 0xFFFF;
        self.data[1] = (count >> 16) & 0xFFFF;
    }

    fn toms_level_data(&self) -> Vec<u8> {
        let tag = Tag::compound([
            ("count", Tag::Int(self.toms_level_count())),
            ("lessThan", Tag::Byte(i8::from(self.data[2] > 0))),
        ]);
        let mut writer = Writer::new();
        writer.nbt(&tag);
        writer.data
    }

    fn toms_level_payload(&self) -> Action {
        Action::Send(TOMS_DATA_CHANNEL, self.toms_level_data())
    }

    fn scroll_filing_cabinet(&mut self, delta: i32) -> Action {
        let row = (self.scroll_row + delta).clamp(0, TOMS_FILING_MAX_ROW);
        if row == self.scroll_row {
            return Action::Consumed;
        }
        self.scroll_row = row;
        self.filing_progress = row as f32 / TOMS_FILING_MAX_ROW as f32;
        Action::Button(row)
    }

    /// FilingCabinetScreen.mouseScrolled: currentScroll -= scrollY / rows, clamped to 0..1,
    /// wherever the cursor is; containerTick then scrolls to (int)(rows * currentScroll + 0.5)
    /// when that row changed.
    fn scroll_filing_cabinet_wheel(&mut self, delta: f32) -> Action {
        let progress =
            f64::from(self.filing_progress) - f64::from(delta) / f64::from(TOMS_FILING_MAX_ROW);
        self.filing_progress = (progress as f32).clamp(0.0, 1.0);
        let row = (f64::from(TOMS_FILING_MAX_ROW as f32 * self.filing_progress) + 0.5) as i32;
        if row == self.scroll_row {
            return Action::Consumed;
        }
        self.scroll_row = row;
        Action::Button(row)
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if slot == 504 && self.variant.has_offhand() {
            return match self.variant {
                Variant::TomsStorageTerminal => Some((0.0, 178.0)),
                Variant::TomsCraftingTerminal => Some((0.0, 232.0)),
                _ => None,
            };
        }
        if (0..36).contains(&slot) && self.variant.has_player_inv() {
            let (px, my, hy) = match self.variant {
                Variant::TomsStorageTerminal => (8.0, 120.0, 178.0),
                Variant::TomsCraftingTerminal => (8.0, 174.0, 232.0),
                Variant::TomsFilingCabinet => (8.0, 121.0, 179.0),
                Variant::ArsStorageLectern => (13.0, 157.0, 215.0),
                Variant::OccStorageController
                | Variant::OccStableWormhole
                | Variant::OccStorageRemote => (8.0, 181.0, 239.0),
                Variant::OccSpiritTransporter => (8.0, 138.0, 196.0),
                Variant::OccOtherworldButcher => (8.0, 111.0, 169.0),
                Variant::OccSatchel => (44.0, 174.0, 232.0),
                _ => (8.0, 84.0, 142.0),
            };
            return match slot {
                0..=8 => Some((px + slot as f32 * 18.0, hy)),
                9..=35 => {
                    let i = slot - 9;
                    Some((px + (i % 9) as f32 * 18.0, my + (i / 9) as f32 * 18.0))
                }
                _ => None,
            };
        }
        let own = slot.checked_sub(300)?;
        if own >= self.variant.own_slots() {
            return None;
        }
        match self.variant {
            Variant::TomsCraftingTerminal => match own {
                0 => Some((120.0, 129.0)),
                1..=9 => {
                    let i = own - 1;
                    Some((26.0 + (i % 3) as f32 * 18.0, 111.0 + (i / 3) as f32 * 18.0))
                }
                _ => None,
            },
            Variant::TomsLevelEmitter => Some((43.0, 38.0)),
            Variant::TomsItemFilter => Some((
                62.0 + (own % 3) as f32 * 18.0,
                17.0 + (own / 3) as f32 * 18.0,
            )),
            Variant::TomsTagItemFilter => Some((8.0, 15.0)),
            Variant::TomsInventoryConfigurator => Some((80.0, 32.0)),
            Variant::TomsFilingCabinet => Some((
                8.0 + (own % 9) as f32 * 18.0,
                18.0 + (own / 9) as f32 * 18.0,
            )),
            Variant::ArsStorageLectern => match own {
                0 => Some((130.0, 37.0)),
                1..=9 => {
                    let i = own - 1;
                    Some((36.0 + (i % 3) as f32 * 18.0, 17.0 + (i / 3) as f32 * 18.0))
                }
                _ => None,
            },
            Variant::OccStorageController
            | Variant::OccStableWormhole
            | Variant::OccStorageRemote => match own {
                0 => Some((178.0, 18.0)),
                1..=9 => {
                    let i = own - 1;
                    Some((85.0 + (i % 3) as f32 * 18.0, (i / 3) as f32 * 18.0))
                }
                10 => Some((13.0, 18.0)),
                _ => None,
            },
            Variant::OccSpirit => Some((152.0, 54.0)),
            Variant::OccSpiritTransporter => match own {
                0 => Some((152.0, 54.0)),
                1..=14 => {
                    let i = own - 1;
                    Some((8.0 + (i % 7) as f32 * 18.0, 84.0 + (i / 7) as f32 * 18.0))
                }
                _ => None,
            },
            Variant::OccOtherworldMiner => match own {
                0..=8 => Some((
                    98.0 + (own % 3) as f32 * 18.0,
                    17.0 + (own / 3) as f32 * 18.0,
                )),
                9 => Some((26.0, 35.0)),
                _ => None,
            },
            Variant::OccOtherworldButcher => match own {
                0..=24 => Some((
                    80.0 + (own % 5) as f32 * 18.0,
                    17.0 + (own / 5) as f32 * 18.0,
                )),
                25 => Some((27.0, 37.0)),
                26 => Some((40.0, 59.0)),
                27 => Some((14.0, 59.0)),
                _ => None,
            },
            Variant::OccSatchel => Some((
                8.0 + (own % 13) as f32 * 18.0,
                8.0 + (own / 13) as f32 * 18.0,
            )),
            Variant::OccRitualSatchelT1 | Variant::OccRitualSatchelT2 => {
                Some((8.0 + (own % 9) as f32 * 18.0, 8.0 + (own / 9) as f32 * 18.0))
            }
            Variant::TomsStorageTerminal | Variant::TomsInventoryLink => None,
        }
    }

    pub(super) fn open_action(&self) -> Action {
        if self.variant.occultism_terminal() {
            Action::Send(OCCULTISM_REQUEST_STACKS_CHANNEL, Vec::new())
        } else {
            Action::Ignored
        }
    }

    pub(super) fn take_cursor_update(&mut self) -> Option<Option<Stack>> {
        self.cursor_update.take()
    }

    fn catalog_layout(&self) -> Option<CatalogLayout> {
        if self.variant.occultism_terminal() && self.autocrafting {
            return None;
        }
        let (x, y, columns, rows) = match self.variant {
            Variant::TomsStorageTerminal => (8.0, 22.0, 10, 5),
            Variant::TomsCraftingTerminal => (8.0, 22.0, 6, 5),
            Variant::ArsStorageLectern => (8.0, 66.0, 10, 5),
            variant if variant.occultism_terminal() => (8.0, 65.0, 11, 6),
            _ => return None,
        };
        Some(CatalogLayout {
            x,
            y,
            columns,
            rows,
        })
    }

    fn matching_entries(&self) -> impl Iterator<Item = (&CatalogKey, &CatalogEntry)> {
        let search = self.search.to_lowercase();
        let mut entries = self
            .catalog
            .iter()
            .filter(move |(_, entry)| {
                entry.count > 0 && (search.is_empty() || entry.search_name.contains(&search))
            })
            .collect::<Vec<_>>();
        if self.variant == Variant::ArsStorageLectern {
            entries.sort_by(|(ka, a), (kb, b)| {
                let order = if self.settings.sort == 0 {
                    b.count.cmp(&a.count)
                } else {
                    a.search_name.cmp(&b.search_name)
                }
                .then_with(|| ka.cmp(kb));
                if self.settings.reverse {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        if self.toms_terminal() && self.toms_sort_available() {
            let mode = self.data[0] & 255;
            entries.sort_by(|(_, a), (_, b)| {
                let ma = self.toms_sort_metadata.get(&a.stack.item);
                let mb = self.toms_sort_metadata.get(&b.stack.item);
                let name = || a.name.cmp(&b.name);
                let order = match mode {
                    0 => b.count.cmp(&a.count).then_with(name),
                    1 => name(),
                    2 => match (ma, mb) {
                        (Some((a, _, _)), Some((b, _, _))) => a
                            .split(':')
                            .next()
                            .cmp(&b.split(':').next())
                            .then_with(name),
                        _ => std::cmp::Ordering::Equal,
                    },
                    3 => b
                        .used_slots
                        .cmp(&a.used_slots)
                        .then_with(|| b.count.cmp(&a.count))
                        .then_with(name),
                    4 => match (
                        ma.and_then(|(_, id, _)| id.as_ref()),
                        mb.and_then(|(_, id, _)| id.as_ref()),
                    ) {
                        (Some(a), Some(b)) => a.cmp(b),
                        _ => std::cmp::Ordering::Equal,
                    },
                    5 => ma
                        .and_then(|(_, _, order)| *order)
                        .unwrap_or(i32::MAX)
                        .cmp(&mb.and_then(|(_, _, order)| *order).unwrap_or(i32::MAX))
                        .then_with(name),
                    _ => std::cmp::Ordering::Equal,
                };
                if self.data[0] & 256 != 0 {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        entries.into_iter()
    }

    fn max_catalog_row(&self, layout: CatalogLayout) -> usize {
        self.matching_catalog_count
            .div_ceil(layout.columns)
            .saturating_sub(layout.rows)
    }

    fn refresh_catalog_view(&mut self) {
        self.matching_catalog_count = self.matching_entries().count();
        if let Some(layout) = self.catalog_layout() {
            self.catalog_row = self.catalog_row.min(self.max_catalog_row(layout));
        }
    }

    fn visible_catalog(&self) -> impl Iterator<Item = ((f32, f32), &CatalogEntry)> {
        self.catalog_layout().into_iter().flat_map(move |layout| {
            self.matching_entries()
                .skip(self.catalog_row * layout.columns)
                .take(layout.rows * layout.columns)
                .enumerate()
                .map(move |(index, (_, entry))| (layout.position(index), entry))
        })
    }

    pub(super) fn visible_entries(&self) -> impl Iterator<Item = ((f32, f32), &Stack, i64)> {
        self.visible_catalog()
            .map(|(point, entry)| (point, &entry.stack, entry.count))
    }

    pub(super) fn wheel_action(&mut self, point: (f32, f32), delta: f32) -> (bool, Action) {
        if self.variant == Variant::TomsFilingCabinet {
            return (true, self.scroll_filing_cabinet_wheel(delta));
        }
        (self.wheel(point, delta), Action::Ignored)
    }

    fn wheel(&mut self, point: (f32, f32), delta: f32) -> bool {
        let Some(layout) = self
            .catalog_layout()
            .filter(|layout| contains(layout.area(), point) || contains(layout.scrollbar(), point))
        else {
            return false;
        };
        let rows = delta.abs().ceil().clamp(0.0, 8.0) as usize;
        self.catalog_row = if delta > 0.0 {
            self.catalog_row.saturating_sub(rows)
        } else {
            self.catalog_row
                .saturating_add(rows)
                .min(self.max_catalog_row(layout))
        };
        true
    }

    pub(super) fn payload(
        &mut self,
        channel: &str,
        bytes: &[u8],
        mut name: impl FnMut(&Stack) -> String,
    ) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            TOMS_DATA_CHANNEL => {
                let tag = r.nbt()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing toms_storage:data bytes"));
                }
                if matches!(
                    self.variant,
                    Variant::TomsStorageTerminal | Variant::TomsCraftingTerminal
                ) {
                    self.apply_toms_catalog(&tag, &mut name)?;
                    if let Some(Tag::String(search)) = tag.get("s") {
                        self.search = search.to_string_lossy();
                        self.catalog_row = 0;
                    }
                    self.refresh_catalog_view();
                }
                if self.variant == Variant::TomsInventoryLink {
                    let channels = match tag.get("list") {
                        Some(Tag::List(channels)) if channels.len() <= 4096 => channels.clone(),
                        None => self.link_channels.clone(),
                        _ => return Err(Error::new("invalid Tom's link channel list")),
                    };
                    if channels.iter().any(|channel| {
                        !matches!(channel.get("id"),Some(Tag::IntArray(id)) if id.len()==4)
                            || !matches!(channel.get("d"), Some(Tag::String(_)))
                            || !matches!(channel.get("p"), Some(Tag::Byte(_)))
                    }) {
                        return Err(Error::new("invalid Tom's link channel"));
                    }
                    let selected = tag.get("selected").cloned();
                    if selected
                        .as_ref()
                        .is_some_and(|id| !matches!(id,Tag::IntArray(id) if id.len()==4))
                    {
                        return Err(Error::new("invalid selected Tom's link UUID"));
                    }
                    self.link_channels = channels;
                    self.selected_link = selected;
                    self.link_row = self
                        .link_row
                        .min(self.link_channels.len().saturating_sub(1) / 5 * 5);
                }
                if self.variant == Variant::TomsTagItemFilter {
                    if let Some(Tag::List(tags)) = tag.get("l") {
                        if tags.len() > 4096
                            || tags.iter().any(|tag| !matches!(tag, Tag::String(_)))
                        {
                            return Err(Error::new("invalid Tom's tag filter list"));
                        }
                        self.search = tags
                            .iter()
                            .filter_map(|tag| {
                                if let Tag::String(tag) = tag {
                                    Some(tag.to_string_lossy())
                                } else {
                                    None
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(",");
                    }
                }
                Ok(true)
            }
            ARS_STORAGE_S2C_CHANNEL if self.variant == Variant::ArsStorageLectern => {
                let search = r.string(32767)?;
                let tabs = r.count(r.remaining())?;
                let mut storage_tabs = Vec::with_capacity(tabs);
                for _ in 0..tabs {
                    storage_tabs.push(r.string(32767)?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars server_to_client_storage bytes"));
                }
                self.search = search;
                storage_tabs.sort();
                storage_tabs.dedup();
                self.storage_tabs = storage_tabs;
                self.tab_row = self
                    .tab_row
                    .min(self.storage_tabs.len().saturating_sub(1) / 5 * 5);
                self.catalog_row = 0;
                self.refresh_catalog_view();
                Ok(true)
            }
            ARS_UPDATE_STORAGE_CHANNEL if self.variant == Variant::ArsStorageLectern => {
                let count = r.count(r.remaining() / 5)?;
                let mut updates = Vec::with_capacity(count);
                for _ in 0..count {
                    let (stack, key) = read_catalog_item(&mut r)?
                        .ok_or_else(|| Error::new("empty Ars storage entry"))?;
                    let count = r.varlong()?;
                    updates.push((key, CatalogEntry::new(stack, count, &mut name)));
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars update_storage_packet bytes"));
                }
                for (key, entry) in updates {
                    if entry.count > 0 {
                        self.catalog.insert(key, entry);
                    } else {
                        self.catalog.remove(&key);
                    }
                }
                self.used_types = self.catalog.len() as i32;
                self.refresh_catalog_view();
                Ok(true)
            }
            ARS_TERMINAL_SETTINGS_CHANNEL if self.variant == Variant::ArsStorageLectern => {
                let settings = if r.bool()? {
                    Some(TerminalSettings::read(&mut r)?)
                } else {
                    None
                };
                let tab = if r.bool()? {
                    Some(r.string(32767)?)
                } else {
                    None
                };
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars terminal_settings bytes"));
                }
                if let Some(settings) = settings {
                    self.settings = settings;
                }
                self.selected_tab = tab;
                self.catalog_row = 0;
                self.refresh_catalog_view();
                Ok(true)
            }
            OCCULTISM_UPDATE_STACKS_CHANNEL if self.variant.occultism_terminal() => {
                let used_types = r.varint()?;
                let stored_total = r.varlong()?;
                let _max_types = r.varint()?;
                let _max_total = r.varlong()?;
                let compressed = r.byte_array(r.remaining())?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing occultism update_stacks bytes"));
                }
                let decompressed = inflate_occultism_catalog(&compressed)?;
                let mut catalog_reader = Reader::new(&decompressed);
                let count = usize::try_from(catalog_reader.i32()?)
                    .map_err(|_| Error::new("negative Occultism catalog size"))?;
                if count > catalog_reader.remaining() / 5 {
                    return Err(Error::new("truncated Occultism catalog"));
                }
                let mut catalog = BTreeMap::new();
                for _ in 0..count {
                    let stack = read_catalog_item(&mut catalog_reader)?;
                    let count = i64::from(catalog_reader.i32()?);
                    if let Some((stack, key)) = stack
                        && count > 0
                    {
                        catalog.insert(key, CatalogEntry::new(stack, count, &mut name));
                    }
                }
                if catalog_reader.remaining() != 0 {
                    return Err(Error::new("trailing Occultism catalog bytes"));
                }
                self.catalog = catalog;
                self.used_types = used_types;
                self.stored_total = stored_total;
                self.refresh_catalog_view();
                Ok(true)
            }
            OCCULTISM_LINKED_MACHINES_CHANNEL if self.variant.occultism_terminal() => {
                let count = usize::try_from(r.i32()?)
                    .map_err(|_| Error::new("negative linked machine count"))?;
                if count > 4096 || count > r.remaining() / 9 {
                    return Err(Error::new("invalid linked machine count"));
                }
                let mut machines = Vec::with_capacity(count);
                for _ in 0..count {
                    machines.push(read_machine(&mut r)?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing linked machine bytes"));
                }
                self.machines = machines;
                self.catalog_row = 0;
                Ok(true)
            }
            OCCULTISM_MOUSE_HELD_CHANNEL if self.variant.occultism_terminal() => {
                let cursor = decode_slot_767(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing occultism update_mouse_held_item bytes",
                    ));
                }
                self.cursor_update = Some(cursor);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn apply_toms_catalog(
        &mut self,
        tag: &Tag,
        name: &mut impl FnMut(&Stack) -> String,
    ) -> Result<()> {
        let Some(Tag::ByteArray(data)) = tag.get("d") else {
            return Ok(());
        };
        let Some(Tag::Short(count)) = tag.get("l") else {
            return Err(Error::new("missing Tom's Storage entry count"));
        };
        let count = usize::try_from(*count)
            .map_err(|_| Error::new("negative Tom's Storage entry count"))?;
        let mut reader = Reader::new(data);
        let mut updates = BTreeMap::<CatalogKey, CatalogEntry>::new();
        for _ in 0..count {
            let flags = reader.u8()?;
            let key = CatalogKey::Toms(reader.varint()?);
            let stack = if flags & 4 == 0 {
                decode_slot_767(&mut reader)?
                    .ok_or_else(|| Error::new("empty Tom's Storage entry"))?
            } else {
                updates
                    .get(&key)
                    .or_else(|| self.catalog.get(&key))
                    .ok_or_else(|| Error::new("unknown Tom's Storage entry ID"))?
                    .stack
                    .clone()
            };
            let (count, used_slots) = if flags & 1 == 0 {
                let count = reader.varlong()?;
                let used = reader.varint()?;
                if used < 0 {
                    return Err(Error::new("negative Tom's Storage physical slot count"));
                }
                (count, used)
            } else {
                (0, 0)
            };
            // Removed entries retain their key for later abbreviated updates.
            let mut entry = CatalogEntry::new(stack, count, name);
            entry.used_slots = used_slots;
            updates.insert(key, entry);
        }
        if reader.remaining() != 0 {
            return Err(Error::new("trailing Tom's Storage catalog bytes"));
        }
        self.catalog.extend(updates);
        self.used_types = self
            .catalog
            .values()
            .filter(|entry| entry.count > 0)
            .count() as i32;
        Ok(())
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    fn has_search_field(&self) -> bool {
        self.catalog_layout().is_some()
            || self.variant.occultism_terminal()
            || matches!(
                self.variant,
                Variant::TomsTagItemFilter
                    | Variant::TomsLevelEmitter
                    | Variant::TomsInventoryLink
                    | Variant::OccSpiritTransporter
            )
    }

    fn toms_terminal(&self) -> bool {
        matches!(
            self.variant,
            Variant::TomsStorageTerminal | Variant::TomsCraftingTerminal
        )
    }

    pub(super) fn needs_toms_sort_metadata(&self) -> bool {
        self.toms_terminal() && self.toms_sort_metadata.is_empty()
    }

    /// Also true when synchronized item metadata (generation > 0) is newer than what was supplied.
    pub(super) fn wants_toms_sort_metadata(&self, generation: u64) -> bool {
        self.needs_toms_sort_metadata()
            || (self.toms_terminal() && generation != 0 && generation != self.toms_sort_generation)
    }

    pub(super) fn set_toms_sort_generation(&mut self, generation: u64) {
        self.toms_sort_generation = generation;
    }

    pub(super) fn set_toms_sort_metadata(
        &mut self,
        items: Vec<(i32, String, Option<String>, Option<i32>)>,
    ) {
        if items.len() > 1_000_000 {
            return;
        }
        self.toms_sort_metadata = items
            .into_iter()
            .map(|(id, name, description, order)| (id, (name, description, order)))
            .collect();
        self.refresh_catalog_view();
    }

    pub(super) fn transporter_entity(&self) -> Option<i32> {
        (self.variant == Variant::OccSpiritTransporter)
            .then_some(self.entity_id)
            .flatten()
    }

    pub(super) fn set_transporter_filter(
        &mut self,
        entity: i32,
        blacklist: Option<bool>,
        tag: Option<&str>,
    ) -> bool {
        if self.transporter_entity() != Some(entity)
            || tag.is_some_and(|tag| tag.chars().count() > 255)
        {
            return false;
        }
        if let Some(blacklist) = blacklist {
            self.blacklist = blacklist;
        }
        if let Some(tag) = tag.filter(|_| !self.focused) {
            self.search = tag.into();
        }
        true
    }

    fn toms_sort_available(&self) -> bool {
        let mode = self.data[0] & 255;
        self.catalog
            .values()
            .filter(|entry| entry.count > 0)
            .all(|entry| match mode {
                0 | 1 | 3 => true,
                2 => self.toms_sort_metadata.contains_key(&entry.stack.item),
                4 => self
                    .toms_sort_metadata
                    .get(&entry.stack.item)
                    .is_some_and(|(_, id, _)| id.is_some()),
                5 => self
                    .toms_sort_metadata
                    .get(&entry.stack.item)
                    .is_some_and(|(_, _, order)| order.is_some()),
                _ => false,
            })
    }

    fn send_toms_profile(&self) -> Action {
        let mut writer = Writer::new();
        writer.nbt(&Tag::compound([(
            "c",
            Tag::compound([
                ("s", Tag::Int(self.data[0])),
                ("m", Tag::Int(self.data[1])),
                ("st", Tag::Int(self.data[2])),
            ]),
        )]));
        Action::Send(TOMS_DATA_CHANNEL, writer.data)
    }

    pub(super) fn clear_linked_controller(&mut self) {
        self.linked_controller = None;
    }

    pub(super) fn controller_host_slot(&self) -> Option<usize> {
        self.remote_host_slot
    }

    pub(super) fn set_linked_controller(&mut self, position: [i32; 3], dimension: &str) {
        if matches!(
            self.variant,
            Variant::OccStorageRemote | Variant::OccStableWormhole
        ) {
            self.linked_controller = Some((position, dimension.to_owned()));
        }
    }

    pub(super) fn set_order_context(&mut self, dimension: &str, order_wire: Option<Vec<u8>>) {
        self.order_context = order_wire.map(|wire| (dimension.to_owned(), wire));
    }

    fn send_settings(&self) -> Action {
        let mut writer = Writer::new();
        writer.bool(true);
        self.settings.write(&mut writer);
        writer.bool(self.selected_tab.is_some());
        if let Some(tab) = &self.selected_tab {
            writer.string(tab);
        }
        Action::Send(ARS_TERMINAL_SETTINGS_CHANNEL, writer.data)
    }

    fn extra_controls(&self) -> Vec<(String, String, [f32; 4])> {
        let mut controls = Vec::new();
        if self.toms_terminal() {
            let mode = (self.data[0] & 255) as usize;
            for (index, (id, label)) in [
                (
                    "toms-sort",
                    format!(
                        "Sort: {}{}",
                        [
                            "Amount",
                            "Name",
                            "Mod",
                            "Space used",
                            "Description ID",
                            "Creative order"
                        ]
                        .get(mode)
                        .unwrap_or(&"Unknown"),
                        if self.toms_sort_available() {
                            ""
                        } else {
                            " (unavailable)"
                        }
                    ),
                ),
                (
                    "toms-reverse",
                    format!("Reverse: {}", self.data[0] & 256 != 0),
                ),
                (
                    "toms-ghost",
                    format!("Ghost items: {}", self.data[0] & 512 == 0),
                ),
                (
                    "toms-controls",
                    format!(
                        "Controls: {}",
                        ["AE", "RS", "Default"][(self.data[1] & 15) as usize % 3]
                    ),
                ),
                ("toms-tall", format!("Tall: {}", self.data[1] & 16 != 0)),
                (
                    "toms-search-auto",
                    format!("Autofill search: {}", self.data[2] & 1 != 0),
                ),
                (
                    "toms-search-keep",
                    format!("Keep search: {}", self.data[2] & 2 != 0),
                ),
                (
                    "toms-search-sync",
                    format!("Sync search: {}", self.data[2] & 4 != 0),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                controls.push((
                    id.into(),
                    label,
                    [204.0, 18.0 + index as f32 * 18.0, 102.0, 15.0],
                ));
            }
        } else if self.variant == Variant::TomsInventoryLink {
            for (i, (id, label)) in [
                ("link-public", format!("Public: {}", self.new_link_public)),
                ("link-create", "Create channel".into()),
                ("link-prev", "Previous".into()),
                ("link-next", "Next".into()),
                ("link-privacy", "Change access".into()),
                ("link-remove", "Remove channel".into()),
            ]
            .into_iter()
            .enumerate()
            {
                controls.push((
                    id.to_owned(),
                    label,
                    [178.0, 18.0 + i as f32 * 18.0, 96.0, 15.0],
                ));
            }
            for (index, channel) in self
                .link_channels
                .iter()
                .enumerate()
                .skip(self.link_row)
                .take(5)
            {
                let Some(Tag::String(label)) = channel.get("d") else {
                    continue;
                };
                controls.push((
                    format!("link-{index}"),
                    label.to_string_lossy(),
                    [
                        8.0,
                        26.0 + (index - self.link_row) as f32 * 24.0,
                        160.0,
                        22.0,
                    ],
                ));
            }
        } else if self.variant == Variant::ArsStorageLectern {
            for (i, (id, label)) in [
                (
                    "sort",
                    format!(
                        "Sort: {}",
                        if self.settings.sort == 0 {
                            "Amount"
                        } else {
                            "Name"
                        }
                    ),
                ),
                ("reverse", format!("Reverse: {}", self.settings.reverse)),
                ("control", format!("Controls: {}", self.settings.control)),
                (
                    "search-sync",
                    format!("Search sync: {}", self.settings.search),
                ),
                ("expanded", format!("Expanded: {}", self.settings.expanded)),
                ("all", "All storage".to_owned()),
                ("tabs-prev", "Previous tabs".to_owned()),
                ("tabs-next", "Next tabs".to_owned()),
            ]
            .into_iter()
            .enumerate()
            {
                controls.push((
                    id.to_owned(),
                    label,
                    [204.0, 18.0 + i as f32 * 17.0, 102.0, 15.0],
                ));
            }
            for (i, tab) in self
                .storage_tabs
                .iter()
                .enumerate()
                .skip(self.tab_row)
                .take(5)
            {
                controls.push((
                    format!("tab-{i}"),
                    tab.clone(),
                    [204.0, 157.0 + (i - self.tab_row) as f32 * 16.0, 102.0, 15.0],
                ));
            }
        } else if self.variant == Variant::TomsLevelEmitter {
            for (index, (x, y, width, amount, _)) in TOMS_LEVEL_AMOUNTS.into_iter().enumerate() {
                controls.push((
                    format!("level-amount-{index}"),
                    format!("{amount:+}"),
                    [x, y + 16.0, width, 20.0],
                ));
            }
        } else if self.variant.occultism_terminal() {
            controls.push((
                "machines".into(),
                if self.autocrafting {
                    "Inventory"
                } else {
                    "Autocrafting"
                }
                .into(),
                [226.0, 18.0, 102.0, 15.0],
            ));
            controls.push((
                "clear-crafting".into(),
                "Clear crafting".into(),
                [226.0, 36.0, 102.0, 15.0],
            ));
            if self.autocrafting {
                controls.push((
                    "machines-prev".into(),
                    "Previous".into(),
                    [226.0, 55.0, 102.0, 15.0],
                ));
                controls.push((
                    "machines-next".into(),
                    "Next".into(),
                    [226.0, 73.0, 102.0, 15.0],
                ));
                for (i, machine) in self
                    .matching_machines()
                    .skip(self.catalog_row * 6)
                    .take(6)
                    .enumerate()
                {
                    let label = if machine.1.name.is_empty() {
                        machine.1.insert_id.clone().unwrap_or_default()
                    } else {
                        machine.1.name.clone()
                    };
                    controls.push((
                        format!("machine-{}", machine.0),
                        label,
                        [8.0, 65.0 + i as f32 * 18.0, 196.0, 16.0],
                    ));
                }
            }
        }
        controls
    }

    fn matching_machines(&self) -> impl Iterator<Item = (usize, &Machine)> {
        let search = self.search.to_lowercase();
        self.machines.iter().enumerate().filter(move |(_, m)| {
            search.is_empty()
                || m.name.to_lowercase().contains(&search)
                || m.insert_id
                    .as_ref()
                    .is_some_and(|id| id.to_lowercase().contains(&search))
        })
    }

    fn extra_click(&mut self, point: (f32, f32), shift: bool) -> Option<Action> {
        let (id, _, _) = self
            .extra_controls()
            .into_iter()
            .find(|(_, _, rect)| contains(*rect, point))?;
        if self.toms_terminal() {
            match id.as_str() {
                "toms-sort" => {
                    self.data[0] = (self.data[0] & !255) | ((self.data[0] & 255) + 1) % 6
                }
                "toms-reverse" => self.data[0] ^= 256,
                "toms-ghost" => self.data[0] ^= 512,
                "toms-controls" => {
                    self.data[1] = (self.data[1] & !15) | ((self.data[1] & 15) + 1) % 3
                }
                "toms-tall" => self.data[1] ^= 16,
                "toms-search-auto" => self.data[2] ^= 1,
                "toms-search-keep" => self.data[2] ^= 2,
                "toms-search-sync" => self.data[2] ^= 4,
                _ => return Some(Action::Consumed),
            }
            self.catalog_row = 0;
            self.refresh_catalog_view();
            return Some(self.send_toms_profile());
        }
        if self.variant == Variant::TomsInventoryLink {
            let tag = match id.as_str() {
                "link-public" => {
                    self.new_link_public = !self.new_link_public;
                    return Some(Action::Consumed);
                }
                "link-create" => {
                    if self.search.trim().is_empty() {
                        return Some(Action::Consumed);
                    }
                    Tag::compound([
                        ("d", Tag::String(self.search.as_str().into())),
                        ("p", Tag::Byte(i8::from(self.new_link_public))),
                    ])
                }
                "link-prev" => {
                    self.link_row = self.link_row.saturating_sub(5);
                    return Some(Action::Consumed);
                }
                "link-next" => {
                    self.link_row =
                        (self.link_row + 5).min(self.link_channels.len().saturating_sub(1) / 5 * 5);
                    return Some(Action::Consumed);
                }
                "link-remove" => Tag::compound([("id", self.selected_link.clone()?)]),
                "link-privacy" => {
                    let selected = self.selected_link.clone()?;
                    let channel = self
                        .link_channels
                        .iter()
                        .find(|channel| channel.get("id") == Some(&selected))?;
                    let public = matches!(channel.get("p"), Some(Tag::Byte(0)));
                    Tag::compound([("id", selected), ("p", Tag::Byte(i8::from(public)))])
                }
                _ => {
                    let index = id.strip_prefix("link-")?.parse::<usize>().ok()?;
                    Tag::compound([
                        ("id", self.link_channels.get(index)?.get("id")?.clone()),
                        ("select", Tag::Byte(1)),
                    ])
                }
            };
            let mut writer = Writer::new();
            writer.nbt(&tag);
            return Some(Action::Send(TOMS_DATA_CHANNEL, writer.data));
        }
        if self.variant == Variant::TomsLevelEmitter {
            let index = id.strip_prefix("level-amount-")?.parse::<usize>().ok()?;
            let (_, _, _, amount, shift_amount) = *TOMS_LEVEL_AMOUNTS.get(index)?;
            let delta = if shift { shift_amount } else { amount };
            let count = self.toms_level_count().wrapping_add(delta).max(0);
            self.set_toms_level_count(count);
            self.search = count.to_string();
            self.focused = false;
            // AmountBtn.evt: textF.setValue(...) fires the responder (one send), then send().
            let data = self.toms_level_data();
            return Some(Action::SendPair([
                (TOMS_DATA_CHANNEL, data.clone()),
                (TOMS_DATA_CHANNEL, data),
            ]));
        }
        if self.variant == Variant::ArsStorageLectern {
            match id.as_str() {
                "sort" => self.settings.sort = 1 - self.settings.sort,
                "reverse" => self.settings.reverse = !self.settings.reverse,
                "control" => self.settings.control = 1 - self.settings.control,
                "search-sync" => self.settings.search = 1 - self.settings.search,
                "expanded" => self.settings.expanded = !self.settings.expanded,
                "all" => self.selected_tab = None,
                "tabs-prev" => {
                    self.tab_row = self.tab_row.saturating_sub(5);
                    return Some(Action::Consumed);
                }
                "tabs-next" => {
                    self.tab_row =
                        (self.tab_row + 5).min(self.storage_tabs.len().saturating_sub(1) / 5 * 5);
                    return Some(Action::Consumed);
                }
                _ => {
                    let index = id.strip_prefix("tab-")?.parse::<usize>().ok()?;
                    self.selected_tab = self.storage_tabs.get(index).cloned();
                }
            }
            self.catalog_row = 0;
            return Some(self.send_settings());
        }
        match id.as_str() {
            "machines" => {
                self.autocrafting = !self.autocrafting;
                self.catalog_row = 0;
            }
            "clear-crafting" => {
                if matches!(
                    self.variant,
                    Variant::OccStableWormhole | Variant::OccStorageRemote
                ) {
                    return Some(Action::SendPair([
                        (OCCULTISM_CLEAR_CRAFTING_CHANNEL, Vec::new()),
                        (OCCULTISM_REQUEST_STACKS_CHANNEL, Vec::new()),
                    ]));
                }
                return Some(Action::Send(OCCULTISM_CLEAR_CRAFTING_CHANNEL, Vec::new()));
            }
            "machines-prev" => self.catalog_row = self.catalog_row.saturating_sub(1),
            "machines-next" => {
                self.catalog_row = (self.catalog_row + 1)
                    .min(self.matching_machines().count().saturating_sub(1) / 6)
            }
            _ => {
                if shift {
                    return Some(Action::Consumed);
                }
                let machine = &self.machines[id.strip_prefix("machine-")?.parse::<usize>().ok()?];
                let Some((target, target_dimension)) = &machine.insert else {
                    return Some(Action::Consumed);
                };
                let Some((dimension, order)) = &self.order_context else {
                    return Some(Action::Consumed);
                };
                let mut reader = Reader::new(order);
                if !matches!(decode_slot_767(&mut reader), Ok(Some(_))) || reader.remaining() != 0 {
                    return Some(Action::Consumed);
                }
                let mut writer = Writer::new();
                let controller = if self.variant == Variant::OccStorageController {
                    self.pos.map(|pos| (pos, dimension.as_str()))
                } else {
                    self.linked_controller
                        .as_ref()
                        .map(|(pos, dimension)| (*pos, dimension.as_str()))
                };
                let Some((pos, controller_dimension)) = controller else {
                    return Some(Action::Consumed);
                };
                writer.i64(pack_block_pos(pos));
                writer.string(controller_dimension);
                writer.i64(*target);
                writer.string(target_dimension);
                writer.bytes(order);
                return Some(Action::Send(OCCULTISM_REQUEST_ORDER_CHANNEL, writer.data));
            }
        }
        Some(Action::Consumed)
    }

    fn search_rect(&self) -> [f32; 4] {
        if self.variant == Variant::OccSpiritTransporter {
            [8.0, 119.0, 160.0, 12.0]
        } else if self.variant.occultism_terminal() {
            [8.0, 46.0, 74.0, 12.0]
        } else if self.variant == Variant::TomsInventoryLink {
            [8.0, 10.0, 160.0, 12.0]
        } else if self.variant == Variant::TomsLevelEmitter {
            [70.0, 41.0, 89.0, 9.0]
        } else if self.variant == Variant::TomsTagItemFilter {
            [8.0, 64.0, 160.0, 12.0]
        } else {
            [80.0, 4.0, 100.0, 12.0]
        }
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::TomsCraftingTerminal => &[("clear", "Clear"), ("poly", "Polymorph")],
            Variant::TomsItemFilter => &[("nbt", "NBT"), ("allow", "Allow/Deny")],
            Variant::TomsTagItemFilter => &[("allow", "Allow/Deny")],
            Variant::TomsInventoryConfigurator => &[
                ("priority", "Priority"),
                ("side", "Side"),
                ("skip", "Skip"),
                ("keep-last", "Keep last"),
                ("filter", "Edit filter"),
                ("select-blocks", "Select blocks"),
                ("reset-blocks", "Reset blocks"),
            ],
            Variant::TomsLevelEmitter => &[("less-than", "Less than")],
            Variant::TomsFilingCabinet => &[("up", "Up"), ("down", "Down")],
            Variant::ArsStorageLectern => &[("clear", "Clear")],
            Variant::OccSpiritTransporter => &[("mode", "Mode")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        if self.variant == Variant::TomsCraftingTerminal {
            [204.0, 180.0 + idx as f32 * 18.0, 102.0, 15.0]
        } else if self.variant == Variant::ArsStorageLectern {
            [130.0, 17.0, 64.0, 15.0]
        } else if matches!(
            self.variant,
            Variant::TomsInventoryConfigurator
                | Variant::TomsItemFilter
                | Variant::TomsTagItemFilter
                | Variant::TomsLevelEmitter
                | Variant::TomsFilingCabinet
        ) {
            [
                178.0,
                18.0 + idx as f32 * 18.0,
                96.0_f32.min(w - 180.0),
                15.0,
            ]
        } else {
            [w - 72.0, 20.0 + idx as f32 * 18.0, 64.0, 15.0]
        }
    }

    pub(super) fn click(
        &mut self,
        point: (f32, f32),
        button: u8,
        shift: bool,
        control: bool,
        space: bool,
        carried: bool,
    ) -> Action {
        if button == 0
            && let Some(action) = self.extra_click(point, shift)
        {
            return action;
        }
        if button == 0 && self.has_search_field() && contains(self.search_rect(), point) {
            self.focused = true;
            return Action::Consumed;
        }
        self.focused = false;
        if button <= 1
            && let Some(layout) = self.catalog_layout()
        {
            let scrollbar @ [_, top, _, height] = layout.scrollbar();
            if button == 0 && contains(scrollbar, point) {
                let progress = ((point.1 - top - 5.0) / (height - 10.0)).clamp(0.0, 1.0);
                self.catalog_row =
                    (progress * self.max_catalog_row(layout) as f32).round() as usize;
                return Action::Consumed;
            }
            if contains(layout.area(), point) {
                let local_index = layout.index(point);
                let (x, y) = layout.position(local_index);
                if !contains([x, y, 16.0, 16.0], point) {
                    return Action::Consumed;
                }
                let index = self.catalog_row * layout.columns + local_index;
                return self.catalog_click(
                    self.matching_entries().nth(index),
                    button,
                    shift,
                    control,
                    carried,
                );
            }
            if space && !self.variant.occultism_terminal() {
                return self.catalog_button(None, 2, false);
            }
        }
        if button != 0 {
            return Action::Ignored;
        }
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                return match (self.variant, act) {
                    (Variant::TomsCraftingTerminal, "clear") => Action::Button(0),
                    (Variant::TomsCraftingTerminal, "poly") => Action::Button(1),
                    (Variant::TomsItemFilter, "nbt") => {
                        Action::Button(i32::from(self.data[0] != 1))
                    }
                    (Variant::TomsItemFilter, "allow") => {
                        Action::Button(2 | i32::from(self.data[1] != 1))
                    }
                    (Variant::TomsTagItemFilter, "allow") => {
                        Action::Button(i32::from(self.data[0] != 1))
                    }
                    (Variant::TomsInventoryConfigurator, "priority") => {
                        Action::Button(((self.data[0] + 1).rem_euclid(5)) << 3)
                    }
                    (Variant::TomsInventoryConfigurator, "side") => {
                        Action::Button(3 | ((self.data[1] + 1).rem_euclid(6) << 3))
                    }
                    (Variant::TomsInventoryConfigurator, "skip") => {
                        Action::Button(4 | (i32::from(self.data[2] == 0) << 3))
                    }
                    (Variant::TomsInventoryConfigurator, "keep-last") => {
                        Action::Button(5 | (i32::from(self.data[3] == 0) << 3))
                    }
                    (Variant::TomsInventoryConfigurator, "filter") => Action::Button(6),
                    (Variant::TomsInventoryConfigurator, "select-blocks") => Action::Button(1),
                    (Variant::TomsInventoryConfigurator, "reset-blocks") => Action::Button(2),
                    (Variant::TomsLevelEmitter, "less-than") => {
                        self.data[2] = i32::from(self.data[2] <= 0);
                        self.toms_level_payload()
                    }
                    (Variant::TomsFilingCabinet, "up") => self.scroll_filing_cabinet(-1),
                    (Variant::TomsFilingCabinet, "down") => self.scroll_filing_cabinet(1),
                    (Variant::ArsStorageLectern, "clear") => Action::Button(0),
                    (Variant::OccSpiritTransporter, "mode") => {
                        let Some(entity) = self.entity_id else {
                            return Action::Consumed;
                        };
                        self.blacklist = !self.blacklist;
                        let mut w = Writer::new();
                        w.bool(self.blacklist);
                        w.i32(entity);
                        Action::Send(OCCULTISM_FILTER_MODE_CHANNEL, w.data)
                    }
                    _ => Action::Consumed,
                };
            }
        }
        Action::Ignored
    }

    fn catalog_click(
        &self,
        entry: Option<(&CatalogKey, &CatalogEntry)>,
        button: u8,
        shift: bool,
        control: bool,
        carried: bool,
    ) -> Action {
        if self.variant.occultism_terminal() {
            let mut writer = Writer::new();
            if carried {
                writer.i32(i32::from(button));
                return Action::Send(OCCULTISM_INSERT_ITEM_CHANNEL, writer.data);
            }
            let Some((CatalogKey::Item(stack), entry)) = entry else {
                return Action::Consumed;
            };
            writer.bytes(stack);
            writer.i32(entry.count.min(i64::from(i32::MAX)) as i32);
            writer.u8(button);
            writer.bool(shift);
            writer.bool(control);
            return Action::Send(OCCULTISM_TAKE_ITEM_CHANNEL, writer.data);
        }
        match (button, shift, control, carried) {
            (0, _, _, true) => self.catalog_button(None, 0, false),
            (0, true, _, false) if entry.is_some() => self.catalog_button(entry, 3, false),
            (0, false, _, false) if entry.is_some() => self.catalog_button(entry, 0, false),
            (1, true, control, _) => self.catalog_button(entry, 1, control),
            (1, false, control, carried) if carried || entry.is_some() => {
                self.catalog_button(entry, if control { 5 } else { 4 }, false)
            }
            _ => Action::Consumed,
        }
    }

    fn catalog_button(
        &self,
        entry: Option<(&CatalogKey, &CatalogEntry)>,
        action: i32,
        transfer_one: bool,
    ) -> Action {
        let mut writer = Writer::new();
        if self.variant == Variant::ArsStorageLectern {
            writer.bool(transfer_one);
            if let Some((CatalogKey::Item(stack), entry)) = entry {
                writer.bool(true);
                writer.bytes(stack);
                writer.varlong(entry.count);
            } else {
                writer.bool(false);
            }
            writer.varint(action);
            return Action::Send(ARS_SLOT_CLICK_CHANNEL, writer.data);
        }

        let flags = u8::from(transfer_one);
        if let Some((CatalogKey::Toms(id), entry)) = entry {
            writer.u8(flags);
            writer.varint(*id);
            writer.varlong(entry.count);
        } else {
            writer.u8(flags | 2);
        }
        writer.varint(action);
        let tag = Tag::compound([("a", Tag::ByteArray(writer.data))]);
        let mut packet = Writer::new();
        packet.nbt(&tag);
        Action::Send(TOMS_DATA_CHANNEL, packet.data)
    }

    pub(super) fn push_text(&mut self, text: &str) -> Action {
        if !self.focused || !self.has_search_field() {
            return Action::Ignored;
        }
        if self.variant == Variant::TomsLevelEmitter {
            let mut used = self.search.encode_utf16().count();
            for ch in text.chars().filter(|c| !c.is_control()) {
                used += ch.len_utf16();
                if used > TOMS_LEVEL_TEXT_LIMIT {
                    break;
                }
                self.search.push(ch);
            }
        } else {
            for ch in text.chars().filter(|c| !c.is_control()) {
                if self.search.len() < 128 {
                    self.search.push(ch);
                }
            }
        }
        self.catalog_row = 0;
        self.refresh_catalog_view();
        self.send_search()
    }

    pub(super) fn key(&mut self, key: KeyCode) -> (bool, Action) {
        if !self.focused {
            return (false, Action::Ignored);
        }
        match key {
            KeyCode::Backspace => {
                self.search.pop();
                self.catalog_row = 0;
                self.refresh_catalog_view();
                (true, self.send_search())
            }
            KeyCode::Enter => {
                self.focused = false;
                (true, self.send_search())
            }
            KeyCode::Escape => {
                self.focused = false;
                (false, Action::Ignored)
            }
            _ => (true, Action::Consumed),
        }
    }

    fn send_search(&mut self) -> Action {
        if self.variant == Variant::OccSpiritTransporter {
            let Some(entity) = self.entity_id else {
                return Action::Consumed;
            };
            if self.search.chars().count() > 255 {
                return Action::Consumed;
            }
            let mut writer = Writer::new();
            writer.string(&self.search);
            writer.i32(entity);
            return Action::Send(OCCULTISM_TAG_FILTER_CHANNEL, writer.data);
        }
        if self.variant == Variant::TomsInventoryLink {
            return Action::Consumed;
        }
        if self.variant == Variant::TomsLevelEmitter {
            let Ok(count) = self.search.parse::<i32>() else {
                return Action::Consumed;
            };
            if count < 0 {
                return Action::Consumed;
            }
            self.set_toms_level_count(count);
            return self.toms_level_payload();
        }
        if self.variant == Variant::TomsTagItemFilter {
            let mut tags: Vec<&str> = Vec::new();
            for tag in self.search.split(',').map(str::trim) {
                if !tag.is_empty() && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
            let tag = Tag::compound([(
                "l",
                Tag::List(
                    tags.into_iter()
                        .map(|tag| Tag::String(tag.into()))
                        .collect(),
                ),
            )]);
            let mut writer = Writer::new();
            writer.nbt(&tag);
            return Action::Send(TOMS_DATA_CHANNEL, writer.data);
        }
        if self.variant.occultism_terminal() {
            return Action::Consumed;
        }
        if self.variant == Variant::ArsStorageLectern {
            let mut w = Writer::new();
            w.string(&self.search);
            return Action::Send(ARS_SEARCH_CHANNEL, w.data);
        }
        let tag = Tag::compound([("s", Tag::String(self.search.as_str().into()))]);
        let mut w = Writer::new();
        w.nbt(&tag);
        Action::Send(TOMS_DATA_CHANNEL, w.data)
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "pos": self.pos,
            "entity_id": self.entity_id,
            "search": self.search,
            "filter_blacklist":self.blacklist,
            "toms_profile": {"sort":self.data[0],"modes":self.data[1],"search":self.data[2]},
            "toms_sort_metadata":self.toms_sort_metadata.len(), "toms_sort_available":self.toms_sort_available(),
            "used_types": self.used_types,
            "stored_total": self.stored_total,
            "tabs": self.storage_tabs,
            "data":self.data,"link_count":self.link_channels.len(),"new_link_public":self.new_link_public,
            "catalog_row": self.catalog_row,
            "selected_tab": self.selected_tab,
            "terminal_settings": { "control": self.settings.control, "reverse": self.settings.reverse,
                "sort": self.settings.sort, "search": self.settings.search, "expanded": self.settings.expanded },
            "autocrafting": self.autocrafting,
            "machines": self.machines.iter().map(|m| json!({"name":m.name,"extract":m.extract,
                "insert":m.insert,"extract_id":m.extract_id,"insert_id":m.insert_id,
                "extract_loaded":m.extract_loaded,"insert_loaded":m.insert_loaded,
                "extract_side":m.extract_side,"insert_side":m.insert_side})).collect::<Vec<_>>(),
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut out = Vec::new();
        if self.has_search_field() {
            let [x, y, w, h] = self.search_rect();
            out.push(Node {
                id: format!("{}-search", self.variant.id()),
                kind: Kind::Field,
                label: Some("Search".into()),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        for (idx, (id, label)) in self.buttons().iter().enumerate() {
            let [x, y, w, h] = self.button_rect(idx);
            out.push(Node {
                id: format!("{}-{id}", self.variant.id()),
                kind: Kind::Button,
                label: Some((*label).to_owned()),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        for (id, label, [x, y, w, h]) in self.extra_controls() {
            out.push(Node {
                id: format!("{}-{id}", self.variant.id()),
                kind: Kind::Button,
                label: Some(label),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        for (index, ((x, y), entry)) in self.visible_catalog().enumerate() {
            out.push(Node {
                id: format!("{}-entry-{index}", self.variant.id()),
                kind: Kind::Button,
                label: Some(format!("{} ({})", entry.name, entry.count)),
                rect: [ox + x, oy + y, 16.0, 16.0],
                enabled: true,
            });
        }
        out
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        cursor: (f32, f32),
    ) {
        let (w, h) = self.variant.size();
        recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        let heading = if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        if self.has_search_field() {
            let [sx, sy, sw, sh] = self.search_rect();
            recessed_panel(
                batch,
                atlas,
                [ox + sx, oy + sy, sw, sh],
                if self.focused { 0xff373737 } else { 0xff242424 },
            );
            batch.text(
                atlas,
                &self.search,
                ox + sx + 3.0,
                oy + sy + 2.0,
                0xffeeeeee,
                false,
            );
        }
        let point = (cursor.0 - ox, cursor.1 - oy);
        if let Some(layout) = self.catalog_layout() {
            for index in 0..layout.rows * layout.columns {
                let (x, y) = layout.position(index);
                let fill = if contains([x, y, 16.0, 16.0], point) {
                    0xffaaaaaa
                } else {
                    0xff8b8b8b
                };
                recessed_panel(batch, atlas, [ox + x, oy + y, 16.0, 16.0], fill);
            }
            let [x, y, width, height] = layout.scrollbar();
            recessed_panel(batch, atlas, [ox + x, oy + y, width, height], 0xff808080);
            let max = self.max_catalog_row(layout);
            let progress = if max == 0 {
                0.0
            } else {
                self.catalog_row as f32 / max as f32
            };
            let thumb_y = oy + y + progress * (height - 10.0);
            batch.fill(
                atlas,
                ox + x + 1.0,
                thumb_y + 1.0,
                width - 2.0,
                8.0,
                0xffc6c6c6,
            );
        }
        for (_, label, rect @ [x, y, bw, bh]) in self.extra_controls() {
            recessed_panel(
                batch,
                atlas,
                [ox + x, oy + y, bw, bh],
                if contains(rect, point) {
                    0xffeeeeee
                } else {
                    0xffaaaaaa
                },
            );
            batch.text(atlas, &label, ox + x + 2.0, oy + y + 3.0, 0xff202020, false);
        }
        for (idx, (_, label)) in self.buttons().iter().enumerate() {
            let rect @ [x, y, bw, bh] = self.button_rect(idx);
            let fill = if contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
    }
}

fn inflate_occultism_catalog(compressed: &[u8]) -> Result<Vec<u8>> {
    use flate2::{Decompress, FlushDecompress, Status};

    let mut decoder = Decompress::new(true);
    let mut catalog = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let input_at = decoder.total_in() as usize;
        let output_at = decoder.total_out();
        let status = decoder
            .decompress(&compressed[input_at..], &mut buffer, FlushDecompress::None)
            .map_err(|err| Error::new(format!("invalid Occultism storage compression: {err}")))?;
        if decoder.total_out() > MAX_OCCULTISM_CATALOG_BYTES {
            return Err(Error::new("Occultism storage catalog exceeds size limit"));
        }
        let written = (decoder.total_out() - output_at) as usize;
        catalog.extend_from_slice(&buffer[..written]);
        if status == Status::StreamEnd {
            if decoder.total_in() as usize != compressed.len() {
                return Err(Error::new("trailing Occultism compressed bytes"));
            }
            return Ok(catalog);
        }
        if written == 0 && decoder.total_in() as usize == input_at {
            return Err(Error::new("truncated Occultism compressed catalog"));
        }
    }
}

fn read_catalog_item(reader: &mut Reader<'_>) -> Result<Option<(Stack, CatalogKey)>> {
    let start = reader.position();
    let Some(stack) = decode_slot_767(reader)? else {
        return Ok(None);
    };
    let wire = reader.since(start);
    let count_size = wire
        .iter()
        .position(|byte| byte & 0x80 == 0)
        .map_or(wire.len(), |last| last + 1);
    // Match ItemStack.copyWithCount(1) while keeping the original registry IDs and components.
    let mut key = vec![1];
    key.extend_from_slice(&wire[count_size..]);
    Ok(Some((stack, CatalogKey::Item(key))))
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    use horizon_protocol::buf::pack_block_pos;

    let mut w = Writer::new();
    match Variant::from_id(id)? {
        Variant::OccStorageController
        | Variant::OccStableWormhole
        | Variant::OccOtherworldMiner
        | Variant::OccOtherworldButcher => w.i64(pack_block_pos([8, 64, 8])),
        Variant::OccStorageRemote => w.varint(4),
        Variant::OccSpirit | Variant::OccSpiritTransporter => w.i32(42),
        Variant::OccSatchel | Variant::OccRitualSatchelT1 | Variant::OccRitualSatchelT2 => {
            w.varint(5);
            w.uuid(0xdeadbeef);
        }
        _ => {}
    }
    Some(w.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item_name(stack: &Stack) -> String {
        format!("item {}", stack.item)
    }

    #[test]
    fn opens_all_nineteen_storage_menus_and_checks_codecs() {
        assert_eq!(IDS.len(), 19);
        for &id in &IDS {
            let st = State::open(id, &fixture_extra(id).unwrap())
                .unwrap()
                .unwrap();
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert!(st.slot_position(internal).is_some());
                }
            }
            let _ = st.nodes((0.0, 0.0));
            let _ = st.status();
        }

        // The configurator has one filter slot and 36 player slots.
        let cfg = State::open("toms_storage:inventory_configurator", &[])
            .unwrap()
            .unwrap();
        let mut shown = vec![0];
        cfg.filter_slots(&mut shown);
        assert!(!shown.contains(&504));
        assert_eq!(cfg.wire_slot_count(), 37);
        assert_eq!(cfg.incoming_slot(37), None);

        // Tom's Terminal Tag::String search S->C and C->S round-trip
        let mut term = State::open("toms_storage:crafting_terminal", &[])
            .unwrap()
            .unwrap();
        let search_tag = Tag::compound([("s", Tag::String("iron".into()))]);
        let mut pw = Writer::new();
        pw.nbt(&search_tag);
        assert!(
            term.payload(TOMS_DATA_CHANNEL, &pw.data, item_name)
                .unwrap()
        );
        assert_eq!(term.search, "iron");
        let sr = term.search_rect();
        assert!(matches!(
            term.click((sr[0] + 2.0, sr[1] + 2.0), 0, false, false, false, false),
            Action::Consumed
        ));
        let Action::Send(ch, out_bytes) = term.push_text("_ingot") else {
            panic!("expected toms_storage:data search update");
        };
        assert_eq!(ch, TOMS_DATA_CHANNEL);
        assert!(
            term.payload(TOMS_DATA_CHANNEL, &out_bytes, item_name)
                .unwrap()
        );
        assert_eq!(term.search, "iron_ingot");

        // Ars storage lectern: 10 own + 36 player
        let mut ars = State::open("ars_nouveau:storage_lectern", &[])
            .unwrap()
            .unwrap();
        assert_eq!(ars.slot_count(), 10);
        assert_eq!(ars.wire_slot_count(), 46);
        assert_eq!(ars.incoming_slot(10), Some(9));
        let mut s2c = Writer::new();
        s2c.string("quartz");
        s2c.varint(1);
        s2c.string("Main");
        assert!(
            ars.payload(ARS_STORAGE_S2C_CHANNEL, &s2c.data, item_name)
                .unwrap()
        );
        assert_eq!(ars.storage_tabs, vec!["Main".to_owned()]);

        // Occultism spirit: player (0..36) before own (36..)
        let spr = State::open(
            "occultism:spirit",
            &fixture_extra("occultism:spirit").unwrap(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(spr.incoming_slot(0), Some(9));
        assert_eq!(spr.incoming_slot(36), Some(300));

        assert!(State::open("occultism:satchel", &[1]).unwrap().is_err());
    }

    fn write_item(w: &mut Writer, item: i32, count: i32) {
        w.varint(count);
        w.varint(item);
        w.varint(0);
        w.varint(0);
    }

    fn toms_data(entries: Vec<u8>, count: i16) -> Vec<u8> {
        let mut w = Writer::new();
        w.nbt(&Tag::compound([
            ("d", Tag::ByteArray(entries)),
            ("l", Tag::Short(count)),
        ]));
        w.data
    }

    #[test]
    fn toms_storage_keeps_entry_ids_across_deltas_and_echoes_the_selected_entry() {
        let mut menu = State::open("toms_storage:storage_terminal", &[])
            .unwrap()
            .unwrap();
        let total = 5_000_000_000;
        let mut initial = Writer::new();
        initial.u8(0);
        initial.varint(21);
        write_item(&mut initial, 7, 1);
        initial.varlong(total);
        initial.varint(12);
        let payload = toms_data(initial.data, 1);
        assert!(
            menu.payload(TOMS_DATA_CHANNEL, &payload, item_name)
                .unwrap()
        );
        assert_eq!(
            menu.visible_entries().next().map(|(_, s, n)| (s.item, n)),
            Some((7, total))
        );

        let Action::Send(TOMS_DATA_CHANNEL, bytes) =
            menu.click((9.0, 23.0), 0, true, false, false, false)
        else {
            panic!("expected Tom's Storage shift-click");
        };
        let tag = Reader::new(&bytes).nbt().unwrap();
        let Some(Tag::ByteArray(action)) = tag.get("a") else {
            panic!("missing Tom's Storage slot action");
        };
        let mut r = Reader::new(action);
        assert_eq!((r.u8().unwrap(), r.varint().unwrap()), (0, 21));
        assert_eq!(r.varlong().unwrap(), total);
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.remaining(), 0);

        let removal = toms_data(vec![5, 21], 1);
        assert!(
            menu.payload(TOMS_DATA_CHANNEL, &removal, item_name)
                .unwrap()
        );
        assert_eq!(menu.visible_entries().count(), 0);

        let readd = toms_data(vec![4, 21, 8, 1], 1);
        assert!(menu.payload(TOMS_DATA_CHANNEL, &readd, item_name).unwrap());
        assert_eq!(
            menu.visible_entries().next().map(|(_, s, n)| (s.item, n)),
            Some((7, 8))
        );
        let malformed = toms_data(vec![5, 21, 4], 2);
        assert!(
            menu.payload(TOMS_DATA_CHANNEL, &malformed, item_name)
                .is_err()
        );
        assert_eq!(menu.visible_entries().next().map(|(_, _, n)| n), Some(8));
    }

    #[test]
    fn ars_storage_keeps_varlong_quantities_and_serializes_take_and_deposit() {
        let mut menu = State::open("ars_nouveau:storage_lectern", &[])
            .unwrap()
            .unwrap();
        let total = 5_000_000_000;
        let mut w = Writer::new();
        w.varint(1);
        write_item(&mut w, 7, 1);
        w.varlong(total);
        assert!(
            menu.payload(ARS_UPDATE_STORAGE_CHANNEL, &w.data, item_name)
                .unwrap()
        );
        assert_eq!(
            menu.visible_entries().next().map(|(_, _, n)| n),
            Some(total)
        );

        let Action::Send(ARS_SLOT_CLICK_CHANNEL, take) =
            menu.click((9.0, 67.0), 1, true, true, false, false)
        else {
            panic!("expected Ars Storage single-item transfer");
        };
        let mut r = Reader::new(&take);
        assert!(r.bool().unwrap());
        assert!(r.bool().unwrap());
        assert_eq!(decode_slot_767(&mut r).unwrap().unwrap().item, 7);
        assert_eq!(r.varlong().unwrap(), total);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.remaining(), 0);

        let Action::Send(ARS_SLOT_CLICK_CHANNEL, deposit) =
            menu.click((9.0, 67.0), 0, false, false, false, true)
        else {
            panic!("expected Ars Storage deposit");
        };
        assert_eq!(deposit, [0, 0, 0]);
        w.data.pop();
        assert!(
            menu.payload(ARS_UPDATE_STORAGE_CHANNEL, &w.data, item_name)
                .is_err()
        );
        assert_eq!(
            menu.visible_entries().next().map(|(_, _, n)| n),
            Some(total)
        );

        let mut remove = Writer::new();
        remove.varint(1);
        write_item(&mut remove, 7, 1);
        remove.varlong(0);
        assert!(
            menu.payload(ARS_UPDATE_STORAGE_CHANNEL, &remove.data, item_name)
                .unwrap()
        );
        assert_eq!(menu.visible_entries().count(), 0);
    }

    #[test]
    fn occultism_catalog_and_cursor_updates_are_atomic_and_use_the_current_menu() {
        use std::io::Write;

        let mut menu = State::open("occultism:storage_controller", &[])
            .unwrap()
            .unwrap();
        let Action::Send(OCCULTISM_REQUEST_STACKS_CHANNEL, request) = menu.open_action() else {
            panic!("expected an Occultism catalog request");
        };
        assert!(request.is_empty());

        let mut raw = Writer::new();
        raw.i32(1);
        write_item(&mut raw, 7, 300);
        raw.i32(700);
        let mut deflater = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        deflater.write_all(&raw.data).unwrap();
        let compressed = deflater.finish().unwrap();
        let packet = |compressed: &[u8]| {
            let mut w = Writer::new();
            w.varint(1);
            w.varlong(700);
            w.varint(16);
            w.varlong(10_000);
            w.byte_array(compressed);
            w.data
        };
        assert!(
            menu.payload(
                OCCULTISM_UPDATE_STACKS_CHANNEL,
                &packet(&compressed),
                item_name
            )
            .unwrap()
        );
        let Action::Send(OCCULTISM_TAKE_ITEM_CHANNEL, take) =
            menu.click((9.0, 66.0), 1, true, false, false, false)
        else {
            panic!("expected Occultism storage item selection");
        };
        assert_eq!(take, [1, 7, 0, 0, 0, 0, 2, 188, 1, 1, 0]);
        let Action::Send(OCCULTISM_INSERT_ITEM_CHANNEL, deposit) =
            menu.click((9.0, 66.0), 0, false, false, false, true)
        else {
            panic!("expected Occultism storage item deposit");
        };
        assert_eq!(deposit, [0, 0, 0, 0]);

        let truncated = packet(&compressed[..compressed.len() - 1]);
        assert!(
            menu.payload(OCCULTISM_UPDATE_STACKS_CHANNEL, &truncated, item_name)
                .is_err()
        );
        assert_eq!(menu.visible_entries().next().map(|(_, _, n)| n), Some(700));

        assert!(
            menu.payload(OCCULTISM_MOUSE_HELD_CHANNEL, &[1, 7, 0, 0], item_name)
                .unwrap()
        );
        assert!(
            menu.payload(OCCULTISM_MOUSE_HELD_CHANNEL, &[0, 1], item_name)
                .is_err()
        );
        assert_eq!(menu.take_cursor_update().flatten().unwrap().item, 7);
        assert!(
            menu.payload(OCCULTISM_MOUSE_HELD_CHANNEL, &[0], item_name)
                .unwrap()
        );
        assert!(matches!(menu.take_cursor_update(), Some(None)));
    }

    #[test]
    fn ars_settings_tabs_are_retained_and_serialize_selected_server_names() {
        let mut menu = State::open("ars_nouveau:storage_lectern", &[])
            .unwrap()
            .unwrap();
        let mut settings = Writer::new();
        settings.bool(true);
        settings.i32(1);
        settings.bool(false);
        settings.i32(1);
        settings.i32(1);
        settings.bool(true);
        settings.bool(true);
        settings.string("Metals");
        menu.payload(ARS_TERMINAL_SETTINGS_CHANNEL, &settings.data, item_name)
            .unwrap();
        let mut tabs = Writer::new();
        tabs.string("");
        tabs.varint(3);
        tabs.string("Wood");
        tabs.string("Metals");
        tabs.string("Wood");
        menu.payload(ARS_STORAGE_S2C_CHANNEL, &tabs.data, item_name)
            .unwrap();
        assert_eq!(menu.storage_tabs, ["Metals", "Wood"]);
        let (_, _, [x, y, _, _]) = menu
            .extra_controls()
            .into_iter()
            .find(|(id, _, _)| id == "tab-1")
            .unwrap();
        let Action::Send(ARS_TERMINAL_SETTINGS_CHANNEL, bytes) =
            menu.click((x + 1.0, y + 1.0), 0, false, false, false, false)
        else {
            panic!("missing tab settings");
        };
        let mut reader = Reader::new(&bytes);
        assert!(reader.bool().unwrap());
        assert_eq!(reader.i32().unwrap(), 1);
        assert!(!reader.bool().unwrap());
        assert_eq!(reader.i32().unwrap(), 1);
        assert_eq!(reader.i32().unwrap(), 1);
        assert!(reader.bool().unwrap());
        assert!(reader.bool().unwrap());
        assert_eq!(reader.string(32767).unwrap(), "Wood");
        assert_eq!(reader.remaining(), 0);
        let mut trailing = settings.data;
        trailing.push(9);
        assert!(
            menu.payload(ARS_TERMINAL_SETTINGS_CHANNEL, &trailing, item_name)
                .is_err()
        );
        assert_eq!(menu.selected_tab.as_deref(), Some("Wood"));
    }

    #[test]
    fn occultism_machine_order_echoes_insert_target_and_order_slot_with_atomic_bounds() {
        let mut menu = State::open(
            "occultism:storage_controller",
            &fixture_extra("occultism:storage_controller").unwrap(),
        )
        .unwrap()
        .unwrap();
        let mut machines = Writer::new();
        machines.i32(1);
        machines.bool(false);
        machines.bool(true);
        machines.string("minecraft:chest");
        machines.bool(true);
        machines.varint(0);
        machines.bool(true);
        machines.i64(pack_block_pos([30, 64, 31]));
        machines.string("minecraft:overworld");
        machines.bool(true);
        machines.string("minecraft:furnace");
        machines.bool(true);
        machines.varint(1);
        machines.string("Smelter");
        menu.payload(OCCULTISM_LINKED_MACHINES_CHANNEL, &machines.data, item_name)
            .unwrap();
        let mut bad = machines.data.clone();
        bad.push(7);
        assert!(
            menu.payload(OCCULTISM_LINKED_MACHINES_CHANNEL, &bad, item_name)
                .is_err()
        );
        assert_eq!(menu.machines.len(), 1);
        assert!(
            menu.payload(
                OCCULTISM_LINKED_MACHINES_CHANNEL,
                &(-1_i32).to_be_bytes(),
                item_name
            )
            .is_err()
        );
        menu.autocrafting = true;
        let mut order = Writer::new();
        write_item(&mut order, 42, 12);
        menu.set_order_context("minecraft:the_nether", Some(order.data.clone()));
        let Action::Send(OCCULTISM_REQUEST_ORDER_CHANNEL, bytes) =
            menu.click((9.0, 66.0), 0, false, false, false, false)
        else {
            panic!("missing order");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(unpack_block_pos(reader.i64().unwrap()), [8, 64, 8]);
        assert_eq!(reader.string(32767).unwrap(), "minecraft:the_nether");
        assert_eq!(unpack_block_pos(reader.i64().unwrap()), [30, 64, 31]);
        assert_eq!(reader.string(32767).unwrap(), "minecraft:overworld");
        let stack = decode_slot_767(&mut reader).unwrap().unwrap();
        assert_eq!((stack.item, stack.count), (42, 12));
        assert_eq!(reader.remaining(), 0);
        menu.set_order_context("minecraft:overworld", Some(vec![0]));
        assert!(matches!(
            menu.click((9.0, 66.0), 0, false, false, false, false),
            Action::Consumed
        ));
    }

    #[test]
    fn toms_configurator_uses_selected_values_and_tag_filter_sends_full_list() {
        let mut menu = State::open("toms_storage:inventory_configurator", &[])
            .unwrap()
            .unwrap();
        menu.set_data(0, 3);
        menu.set_data(1, 4);
        menu.set_data(2, 0);
        menu.set_data(3, 1);
        for (index, expected) in [(0, 32), (1, 43), (2, 12), (3, 5), (4, 6), (5, 1), (6, 2)] {
            let [x, y, _, _] = menu.button_rect(index);
            assert!(
                matches!(menu.click((x+1.0,y+1.0),0,false,false,false,false),Action::Button(value) if value==expected)
            );
        }
        let mut tags = State::open("toms_storage:tag_item_filter", &[])
            .unwrap()
            .unwrap();
        tags.search = "c:ingots/iron, minecraft:logs".into();
        let Action::Send(TOMS_DATA_CHANNEL, bytes) = tags.send_search() else {
            panic!("missing tag filter");
        };
        let tag = Reader::new(&bytes).nbt().unwrap();
        assert_eq!(
            tag.get("l"),
            Some(&Tag::List(vec![
                Tag::String("c:ingots/iron".into()),
                Tag::String("minecraft:logs".into())
            ]))
        );
    }

    #[test]
    fn toms_link_selects_real_server_uuid_and_rejects_malformed_replacement() {
        let mut menu = State::open("toms_storage:inventory_link", &[])
            .unwrap()
            .unwrap();
        let id = Tag::IntArray(vec![1, 2, 3, 4]);
        let channel = Tag::compound([
            ("id", id.clone()),
            ("d", Tag::String("Workshop".into())),
            ("p", Tag::Byte(1)),
        ]);
        let mut packet = Writer::new();
        packet.nbt(&Tag::compound([("list", Tag::List(vec![channel]))]));
        menu.payload(TOMS_DATA_CHANNEL, &packet.data, item_name)
            .unwrap();
        let Action::Send(TOMS_DATA_CHANNEL, bytes) =
            menu.click((9.0, 27.0), 0, false, false, false, false)
        else {
            panic!("missing channel selection");
        };
        let tag = Reader::new(&bytes).nbt().unwrap();
        assert_eq!(tag.get("id"), Some(&id));
        assert_eq!(tag.get("select"), Some(&Tag::Byte(1)));
        let mut bad = Writer::new();
        bad.nbt(&Tag::compound([("list", Tag::List(vec![Tag::Int(1)]))]));
        assert!(
            menu.payload(TOMS_DATA_CHANNEL, &bad.data, item_name)
                .is_err()
        );
        assert_eq!(menu.link_channels.len(), 1);
    }

    #[test]
    fn toms_profile_sends_all_current_source_fields_and_keeps_physical_slot_sorting() {
        for id in [
            "toms_storage:storage_terminal",
            "toms_storage:crafting_terminal",
        ] {
            let mut menu = State::open(id, &[]).unwrap().unwrap();
            menu.set_data(0, 3 | 512);
            menu.set_data(1, 17);
            menu.set_data(2, 5);
            let (_, _, [x, y, _, _]) = menu
                .extra_controls()
                .into_iter()
                .find(|(id, _, _)| id == "toms-reverse")
                .unwrap();
            let Action::Send(TOMS_DATA_CHANNEL, bytes) =
                menu.click((x + 1.0, y + 1.0), 0, false, false, false, false)
            else {
                panic!("missing profile");
            };
            let tag = Reader::new(&bytes).nbt().unwrap();
            let profile = tag.get("c").unwrap();
            assert_eq!(profile.get("s"), Some(&Tag::Int(3 | 512 | 256)));
            assert_eq!(profile.get("m"), Some(&Tag::Int(17)));
            assert_eq!(profile.get("st"), Some(&Tag::Int(5)));
            let mut packet = Writer::new();
            for (key, item, quantity, used) in [(1, 7, 100, 1), (2, 8, 2, 10)] {
                packet.u8(0);
                packet.varint(key);
                write_item(&mut packet, item, 1);
                packet.varlong(quantity);
                packet.varint(used);
            }
            menu.payload(TOMS_DATA_CHANNEL, &toms_data(packet.data, 2), item_name)
                .unwrap();
            menu.set_data(0, 3);
            assert_eq!(menu.visible_entries().next().unwrap().1.item, 8);
        }
    }

    #[test]
    fn transporter_filter_hydrates_only_opening_entity_and_sends_exact_tag_packet() {
        let mut menu = State::open(
            "occultism:spirit_transporter",
            &fixture_extra("occultism:spirit_transporter").unwrap(),
        )
        .unwrap()
        .unwrap();
        assert!(!menu.set_transporter_filter(99, Some(true), Some("c:logs")));
        assert!(menu.set_transporter_filter(42, Some(true), Some("c:ingots")));
        assert!(menu.blacklist);
        let Action::Send(OCCULTISM_TAG_FILTER_CHANNEL, bytes) = menu.send_search() else {
            panic!("missing tag filter");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.string(255).unwrap(), "c:ingots");
        assert_eq!(reader.i32().unwrap(), 42);
        assert_eq!(reader.remaining(), 0);
        assert!(!menu.set_transporter_filter(42, None, Some(&"a".repeat(256))));
    }

    fn toms_terminal_with_catalog() -> State {
        let mut menu = State::open("toms_storage:storage_terminal", &[])
            .unwrap()
            .unwrap();
        let mut packet = Writer::new();
        for (key, item) in [(1, 7), (2, 8)] {
            packet.u8(0);
            packet.varint(key);
            write_item(&mut packet, item, 1);
            packet.varlong(10);
            packet.varint(1);
        }
        menu.payload(TOMS_DATA_CHANNEL, &toms_data(packet.data, 2), item_name)
            .unwrap();
        assert!(menu.catalog.values().any(|entry| entry.count > 0));
        menu
    }

    #[test]
    fn toms_sort_metadata_is_needed_only_by_terminals_that_have_none() {
        for id in [
            "toms_storage:storage_terminal",
            "toms_storage:crafting_terminal",
        ] {
            let mut menu = State::open(id, &[]).unwrap().unwrap();
            assert!(menu.needs_toms_sort_metadata(), "{id}");
            menu.set_toms_sort_metadata(vec![(7, "minecraft:stone".into(), None, None)]);
            assert!(!menu.needs_toms_sort_metadata(), "{id}");
        }
        for id in [
            "toms_storage:level_emitter",
            "toms_storage:inventory_link",
            "toms_storage:item_filter",
            "toms_storage:filing_cabinet",
        ] {
            let menu = State::open(id, &fixture_extra(id).unwrap())
                .unwrap()
                .unwrap();
            assert!(!menu.needs_toms_sort_metadata(), "{id}");
        }
    }

    #[test]
    fn toms_sort_metadata_stays_needed_while_the_supplied_list_is_empty() {
        let mut menu = State::open("toms_storage:storage_terminal", &[])
            .unwrap()
            .unwrap();
        menu.set_toms_sort_metadata(Vec::new());
        assert!(menu.needs_toms_sort_metadata());
    }

    #[test]
    fn toms_sort_modes_needing_description_ids_or_creative_order_are_unavailable_without_them() {
        let mut menu = toms_terminal_with_catalog();
        menu.set_toms_sort_metadata(vec![
            (7, "minecraft:stone".into(), None, None),
            (8, "create:cogwheel".into(), None, None),
        ]);
        for (mode, available) in [
            (0, true),
            (1, true),
            (2, true),
            (3, true),
            (4, false),
            (5, false),
        ] {
            menu.set_data(0, mode);
            assert_eq!(menu.toms_sort_available(), available, "mode {mode}");
        }
    }

    #[test]
    fn toms_sort_modes_become_available_only_when_every_catalog_entry_has_the_metadata() {
        let mut menu = toms_terminal_with_catalog();
        menu.set_toms_sort_metadata(vec![
            (
                7,
                "minecraft:stone".into(),
                Some("block.minecraft.stone".into()),
                Some(3),
            ),
            (8, "create:cogwheel".into(), None, None),
        ]);
        menu.set_data(0, 4);
        assert!(!menu.toms_sort_available());
        menu.set_data(0, 5);
        assert!(!menu.toms_sort_available());
        menu.set_toms_sort_metadata(vec![
            (
                7,
                "minecraft:stone".into(),
                Some("block.minecraft.stone".into()),
                Some(3),
            ),
            (
                8,
                "create:cogwheel".into(),
                Some("block.create.cogwheel".into()),
                Some(9),
            ),
        ]);
        for mode in [4, 5] {
            menu.set_data(0, mode);
            assert!(menu.toms_sort_available(), "mode {mode}");
        }
    }

    #[test]
    fn toms_sort_by_mod_is_unavailable_when_an_entry_has_no_metadata_row() {
        let mut menu = toms_terminal_with_catalog();
        menu.set_toms_sort_metadata(vec![(7, "minecraft:stone".into(), None, None)]);
        menu.set_data(0, 2);
        assert!(!menu.toms_sort_available());
        menu.set_data(0, 6);
        assert!(!menu.toms_sort_available());
    }

    fn level_emitter_packet(action: Action) -> (i32, i8) {
        let Action::Send(TOMS_DATA_CHANNEL, bytes) = action else {
            panic!("expected a Tom's level emitter data packet");
        };
        let tag = Reader::new(&bytes).nbt().unwrap();
        let Some(Tag::Int(count)) = tag.get("count") else {
            panic!("missing count");
        };
        let Some(Tag::Byte(less_than)) = tag.get("lessThan") else {
            panic!("missing lessThan");
        };
        (*count, *less_than)
    }

    // LevelEmitterScreen$AmountBtn.evt: textF.setValue fires the responder's send(), then
    // evt calls send() again, so one click is two identical packets.
    fn level_emitter_pair(action: Action) -> (i32, i8) {
        let Action::SendPair([first, second]) = action else {
            panic!("expected two level emitter data packets");
        };
        assert_eq!(first, second);
        level_emitter_packet(Action::Send(first.0, first.1))
    }

    #[test]
    fn toms_level_emitter_uses_int_data_slots_last_valid_count_and_amount_buttons() {
        let mut menu = State::open("toms_storage:level_emitter", &[])
            .unwrap()
            .unwrap();
        // LevelEmitterMenu: IntDataSlots keeps `count` in data slots 0 (low 16 bits) and
        // 1 (high 16 bits), merged as (old & ~(0xFFFF << s)) | ((v & 0xFFFF) << s). Vanilla
        // sends each slot as a short, so 100000 arrives as -31072 and 1.
        menu.set_data(0, -31_072);
        menu.set_data(1, 1);
        assert_eq!(menu.search, "100000");
        // Data slot 2 is lessThan, read as `v > 0`; LevelEmitterScreen.send() writes the
        // menu's count, so toggling still sends 100000.
        menu.set_data(2, 1);
        let [x, y, _, _] = menu.button_rect(0);
        let toggle = (x + 1.0, y + 1.0);
        assert_eq!(
            level_emitter_packet(menu.click(toggle, 0, false, false, false, false)),
            (100_000, 0)
        );
        // The text responder only accepts Integer.parseInt(text) >= 0; anything else keeps
        // the last valid count and sends nothing.
        for invalid in ["-5", "12a", ""] {
            menu.search = invalid.into();
            assert!(matches!(menu.send_search(), Action::Consumed), "{invalid}");
        }
        assert_eq!(
            level_emitter_packet(menu.click(toggle, 0, false, false, false, false)),
            (100_000, 1)
        );
        menu.search = "42".into();
        assert_eq!(level_emitter_packet(menu.send_search()), (42, 1));
        assert_eq!((menu.data[0], menu.data[1]), (42, 0));
        // LevelEmitterScreen.init: EditBox at (70, 41, 89, 9) and eight AmountBtn at
        // (x, y + 16, w, 20) adding v, or sv with shift, then clamping negatives to 0.
        assert_eq!(menu.search_rect(), [70.0, 41.0, 89.0, 9.0]);
        let controls = menu.extra_controls();
        assert_eq!(controls.len(), 8);
        assert_eq!(controls[0].1, "+1");
        assert_eq!(controls[0].2, [20.0, 16.0, 20.0, 20.0]);
        assert_eq!(controls[3].1, "+1000");
        assert_eq!(controls[3].2, [110.0, 16.0, 35.0, 20.0]);
        assert_eq!(controls[7].1, "-1000");
        assert_eq!(controls[7].2, [110.0, 56.0, 35.0, 20.0]);
        let plus = (111.0, 17.0);
        let minus = (111.0, 57.0);
        assert_eq!(
            level_emitter_pair(menu.click(plus, 0, false, false, false, false)),
            (1042, 1)
        );
        assert_eq!(
            level_emitter_pair(menu.click(plus, 0, true, false, false, false)),
            (1106, 1)
        );
        assert_eq!(menu.search, "1106");
        assert_eq!(
            level_emitter_pair(menu.click(minus, 0, false, false, false, false)),
            (106, 1)
        );
        assert_eq!(
            level_emitter_pair(menu.click(minus, 0, false, false, false, false)),
            (0, 1)
        );
        // Java int addition wraps before the clamp: i32::MAX + 1 becomes 0.
        menu.search = i32::MAX.to_string();
        assert_eq!(level_emitter_packet(menu.send_search()), (i32::MAX, 1));
        assert_eq!(
            level_emitter_pair(menu.click((21.0, 17.0), 0, false, false, false, false)),
            (0, 1)
        );
        // PhantomSlot (43, 38), then player rows at y 84 and hotbar at y 142.
        assert_eq!(menu.incoming_slot(0), Some(300));
        assert_eq!(menu.slot_position(300), Some((43.0, 38.0)));
        assert_eq!(menu.incoming_slot(1), Some(9));
        assert_eq!(menu.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(menu.incoming_slot(28), Some(0));
        assert_eq!(menu.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(menu.incoming_slot(37), None);
    }

    #[test]
    fn toms_item_filter_buttons_send_id_and_new_state_from_java_data_slots() {
        let mut menu = State::open("toms_storage:item_filter", &[])
            .unwrap()
            .unwrap();
        // ItemFilterMenu: data slot 0 is matchNBT and slot 1 is allowList, both read as
        // `v == 1`. ItemFilterScreen.click(id, state) sends (id << 1) | state with id 0 for
        // matchNBT and id 1 for allowList; the toggle sends the opposite of the shown state.
        let [nx, ny, _, _] = menu.button_rect(0);
        let [ax, ay, _, _] = menu.button_rect(1);
        for (value, nbt, allow) in [(0, 1, 3), (1, 0, 2), (2, 1, 3), (-1, 1, 3)] {
            menu.set_data(0, value);
            menu.set_data(1, value);
            assert!(
                matches!(menu.click((nx + 1.0, ny + 1.0), 0, false, false, false, false), Action::Button(b) if b == nbt),
                "matchNBT data {value}"
            );
            assert!(
                matches!(menu.click((ax + 1.0, ay + 1.0), 0, false, false, false, false), Action::Button(b) if b == allow),
                "allowList data {value}"
            );
        }
        // Nine PhantomSlots at (62 + c * 18, 17 + r * 18), then the player inventory.
        assert_eq!(menu.incoming_slot(0), Some(300));
        assert_eq!(menu.incoming_slot(8), Some(308));
        assert_eq!(menu.slot_position(300), Some((62.0, 17.0)));
        assert_eq!(menu.slot_position(304), Some((80.0, 35.0)));
        assert_eq!(menu.slot_position(308), Some((98.0, 53.0)));
        assert_eq!(menu.slot_position(309), None);
        assert_eq!(menu.incoming_slot(9), Some(9));
        assert_eq!(menu.incoming_slot(36), Some(0));
        assert_eq!(menu.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(menu.incoming_slot(45), None);
    }

    #[test]
    fn toms_tag_item_filter_allow_button_and_add_never_duplicates_tags() {
        let mut menu = State::open("toms_storage:tag_item_filter", &[])
            .unwrap()
            .unwrap();
        // TagItemFilterMenu: data slot 0 is allowList, read as `v == 1`;
        // TagItemFilterScreen.click(0, state) sends (0 << 1) | state.
        let [x, y, _, _] = menu.button_rect(0);
        for (value, expected) in [(0, 1), (1, 0), (2, 1)] {
            menu.set_data(0, value);
            assert!(
                matches!(menu.click((x + 1.0, y + 1.0), 0, false, false, false, false), Action::Button(b) if b == expected),
                "allowList data {value}"
            );
        }
        // The add button only appends a tag when `!filterTags.contains(tag)`; sync() then
        // sends {l: [tags in order]}.
        menu.search = "c:ingots, minecraft:logs, c:ingots,,minecraft:logs".into();
        let Action::Send(TOMS_DATA_CHANNEL, bytes) = menu.send_search() else {
            panic!("missing tag filter sync");
        };
        assert_eq!(
            Reader::new(&bytes).nbt().unwrap().get("l"),
            Some(&Tag::List(vec![
                Tag::String("c:ingots".into()),
                Tag::String("minecraft:logs".into()),
            ]))
        );
        // One PhantomSlot at (8, 15).
        assert_eq!(menu.incoming_slot(0), Some(300));
        assert_eq!(menu.slot_position(300), Some((8.0, 15.0)));
        assert_eq!(menu.incoming_slot(1), Some(9));
        assert_eq!(menu.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(menu.incoming_slot(37), None);
    }

    #[test]
    fn toms_filing_cabinet_sends_only_changed_rows_and_maps_its_45_slot_window() {
        let mut menu = State::open("toms_storage:filing_cabinet", &[])
            .unwrap()
            .unwrap();
        // FilingCabinetScreen: imageHeight = 114 + 5 rows * 18.
        assert_eq!(menu.variant.size().1, 204.0);
        // containerTick only calls scroll(row) -> setRow + button click when the row
        // changed; the row is capped at (512 + 8) / 9 - 5 = 52.
        let [ux, uy, _, _] = menu.button_rect(0);
        let [dx, dy, _, _] = menu.button_rect(1);
        let up = (ux + 1.0, uy + 1.0);
        let down = (dx + 1.0, dy + 1.0);
        assert!(matches!(
            menu.click(up, 0, false, false, false, false),
            Action::Consumed
        ));
        for row in 1..=52 {
            assert!(
                matches!(menu.click(down, 0, false, false, false, false), Action::Button(b) if b == row),
                "row {row}"
            );
        }
        assert!(matches!(
            menu.click(down, 0, false, false, false, false),
            Action::Consumed
        ));
        assert!(matches!(
            menu.click(up, 0, false, false, false, false),
            Action::Button(51)
        ));
        // FilingCabinetMenu: 45 slots at (8 + c * 18, 18 + r * 18), player rows at
        // 103 + r * 18 + 18 and hotbar at 161 + 18.
        assert_eq!(menu.incoming_slot(0), Some(300));
        assert_eq!(menu.slot_position(300), Some((8.0, 18.0)));
        assert_eq!(menu.incoming_slot(44), Some(344));
        assert_eq!(menu.slot_position(344), Some((152.0, 90.0)));
        assert_eq!(menu.incoming_slot(45), Some(9));
        assert_eq!(menu.slot_position(9), Some((8.0, 121.0)));
        assert_eq!(menu.incoming_slot(71), Some(35));
        assert_eq!(menu.slot_position(35), Some((152.0, 157.0)));
        assert_eq!(menu.incoming_slot(72), Some(0));
        assert_eq!(menu.slot_position(0), Some((8.0, 179.0)));
        assert_eq!(menu.incoming_slot(81), None);
    }

    #[test]
    fn toms_level_emitter_amount_click_sends_two_identical_packets_and_text_caps_at_100_chars() {
        let mut menu = State::open("toms_storage:level_emitter", &[])
            .unwrap()
            .unwrap();
        menu.set_data(2, 1);
        // AmountBtn.evt: count += v; textF.setValue(count) -> responder send(); then send().
        let Action::SendPair(packets) = menu.click((111.0, 17.0), 0, false, false, false, false)
        else {
            panic!("expected the responder send and the explicit send");
        };
        let mut expected = Writer::new();
        expected.nbt(&Tag::compound([
            ("count", Tag::Int(1000)),
            ("lessThan", Tag::Byte(1)),
        ]));
        assert_eq!(packets[0], (TOMS_DATA_CHANNEL, expected.data.clone()));
        assert_eq!(packets[1], (TOMS_DATA_CHANNEL, expected.data));
        // LevelEmitterScreen.init: textF.setMaxLength(100) counts characters, not bytes.
        menu.search.clear();
        menu.focused = true;
        menu.push_text(&"7".repeat(150));
        assert_eq!(menu.search.chars().count(), 100);
        menu.push_text("9");
        assert_eq!(menu.search.chars().count(), 100);
        menu.search.clear();
        menu.push_text(&"\u{e9}".repeat(120));
        assert_eq!(menu.search.chars().count(), 100);
        assert_eq!(menu.search.len(), 200);
        // Other Tom's text fields keep the 128-byte cap.
        let mut filter = State::open("toms_storage:tag_item_filter", &[])
            .unwrap()
            .unwrap();
        filter.focused = true;
        filter.push_text(&"a".repeat(200));
        assert_eq!(filter.search.len(), 128);
    }

    #[test]
    fn toms_filing_cabinet_wheel_scrolls_like_java_mouse_scrolled() {
        let mut menu = State::open("toms_storage:filing_cabinet", &[])
            .unwrap()
            .unwrap();
        // FilingCabinetScreen.mouseScrolled: currentScroll -= scrollY / 52 (clamped to 0..1)
        // anywhere on screen; containerTick scrolls to (int)(52 * currentScroll + 0.5).
        let outside = (-50.0, -50.0);
        assert!(matches!(
            menu.wheel_action(outside, 1.0),
            (true, Action::Consumed)
        ));
        for row in 1..=3 {
            assert!(
                matches!(menu.wheel_action(outside, -1.0), (true, Action::Button(b)) if b == row),
                "row {row}"
            );
        }
        assert!(matches!(
            menu.wheel_action((10.0, 10.0), 1.0),
            (true, Action::Button(2))
        ));
        // A fractional wheel accumulates in currentScroll before the row changes.
        assert!(matches!(
            menu.wheel_action(outside, -0.4),
            (true, Action::Consumed)
        ));
        assert!(matches!(
            menu.wheel_action(outside, -0.4),
            (true, Action::Button(3))
        ));
        // The scrollbar is clamped at 52 rows.
        assert!(matches!(
            menu.wheel_action(outside, -1000.0),
            (true, Action::Button(52))
        ));
        assert!(matches!(
            menu.wheel_action(outside, -1.0),
            (true, Action::Consumed)
        ));
        // The Up/Down buttons keep the wheel in step.
        let [ux, uy, _, _] = menu.button_rect(0);
        assert!(matches!(
            menu.click((ux + 1.0, uy + 1.0), 0, false, false, false, false),
            Action::Button(51)
        ));
        assert!(matches!(
            menu.wheel_action(outside, 1.0),
            (true, Action::Button(50))
        ));
        // Other menus keep their own wheel handling and send nothing here.
        let mut emitter = State::open("toms_storage:level_emitter", &[])
            .unwrap()
            .unwrap();
        assert!(matches!(
            emitter.wheel_action(outside, 1.0),
            (false, Action::Ignored)
        ));
    }

    fn assert_occultism_open_bounds(id: &str, extra: &[u8]) {
        for end in 0..extra.len() {
            assert!(State::open(id, &extra[..end]).unwrap().is_err(), "{id}: {end}");
        }
        let mut trailing = extra.to_vec();
        trailing.push(0);
        assert!(State::open(id, &trailing).unwrap().is_err(), "{id}");
    }

    fn assert_occultism_player_slots(
        state: &State,
        own: usize,
        x: f32,
        main_y: f32,
        hotbar_y: f32,
    ) {
        assert_eq!(state.slot_count(), own);
        assert_eq!(state.wire_slot_count(), own + 36);
        for index in 0..27 {
            let internal = 9 + index;
            assert_eq!(state.incoming_slot(own + index), Some(internal));
            let point = (
                x + (index % 9) as f32 * 18.0,
                main_y + (index / 9) as f32 * 18.0,
            );
            assert_eq!(state.slot_position(internal), Some(point));
        }
        for index in 0..9 {
            assert_eq!(state.incoming_slot(own + 27 + index), Some(index));
            assert_eq!(
                state.slot_position(index),
                Some((x + index as f32 * 18.0, hotbar_y))
            );
        }
        assert_eq!(state.incoming_slot(own + 36), None);
    }

    #[test]
    fn occultism_butcher_uses_battlefield_slot_order_and_192_pixel_screen() {
        // OccultismContainers, DimensionalBattlefieldContainer and DimensionalBattlefieldScreen.
        let id = Variant::OccOtherworldButcher.id();
        let pos = [-25, 71, 30];
        let bytes = pack_block_pos(pos).to_be_bytes();
        let state = State::open(id, &bytes).unwrap().unwrap();
        assert_occultism_open_bounds(id, &bytes);
        assert_eq!(state.context_target(), Some(pos));
        assert_eq!(state.variant.size(), (176.0, 192.0));
        for wire in 0..25 {
            assert_eq!(state.incoming_slot(wire), Some(300 + wire));
            assert_eq!(
                state.slot_position(300 + wire),
                Some((80.0 + (wire % 5) as f32 * 18.0, 17.0 + (wire / 5) as f32 * 18.0))
            );
        }
        for (wire, point) in [(25, (27.0, 37.0)), (26, (40.0, 59.0)), (27, (14.0, 59.0))] {
            assert_eq!(state.incoming_slot(wire), Some(300 + wire));
            assert_eq!(state.slot_position(300 + wire), Some(point));
        }
        assert_occultism_player_slots(&state, 28, 8.0, 111.0, 169.0);
        assert!(state.nodes((0.0, 0.0)).is_empty());
    }

    #[test]
    fn occultism_miner_requires_block_position_and_places_output_before_spirit() {
        // OccultismContainers, DimensionalMineshaftContainer and DimensionalMineshaftScreen.
        let id = Variant::OccOtherworldMiner.id();
        let pos = [19, -20, -33];
        let bytes = pack_block_pos(pos).to_be_bytes();
        let state = State::open(id, &bytes).unwrap().unwrap();
        assert_occultism_open_bounds(id, &bytes);
        assert_eq!(state.context_target(), Some(pos));
        assert_eq!(state.variant.size(), (176.0, 166.0));
        for wire in 0..9 {
            assert_eq!(state.incoming_slot(wire), Some(300 + wire));
            assert_eq!(
                state.slot_position(300 + wire),
                Some((98.0 + (wire % 3) as f32 * 18.0, 17.0 + (wire / 3) as f32 * 18.0))
            );
        }
        assert_eq!(state.incoming_slot(9), Some(309));
        assert_eq!(state.slot_position(309), Some((26.0, 35.0)));
        assert_occultism_player_slots(&state, 10, 8.0, 84.0, 142.0);
        assert!(state.nodes((0.0, 0.0)).is_empty());
    }

    fn assert_occultism_satchel(
        variant: Variant,
        rows: usize,
        columns: usize,
        size: (f32, f32),
        player: (f32, f32, f32),
    ) {
        let id = variant.id();
        let mut extra = Writer::new();
        extra.varint(5);
        extra.uuid(0x01234567_89abcdef_fedcba98_76543210);
        let state = State::open(id, &extra.data).unwrap().unwrap();
        assert_occultism_open_bounds(id, &extra.data);
        assert_eq!(state.variant.size(), size);
        for wire in 0..rows * columns {
            let internal = 300 + wire;
            assert_eq!(state.incoming_slot(wire), Some(internal));
            assert_eq!(
                state.slot_position(internal),
                Some((
                    8.0 + (wire % columns) as f32 * 18.0,
                    8.0 + (wire / columns) as f32 * 18.0,
                ))
            );
        }
        assert_occultism_player_slots(&state, rows * columns, player.0, player.1, player.2);
        assert!(!state.slot_locked(5));
        assert!(state.nodes((0.0, 0.0)).is_empty());
    }

    #[test]
    fn occultism_ritual_satchel_t1_uses_four_rows_and_regular_player_slots() {
        // RitualSatchelT1Container, RitualSatchelContainer and RitualSatchelScreen.
        assert_occultism_satchel(
            Variant::OccRitualSatchelT1, 4, 9, (176.0, 166.0), (8.0, 84.0, 142.0),
        );
    }

    #[test]
    fn occultism_ritual_satchel_t2_uses_four_rows_and_regular_player_slots() {
        // RitualSatchelT2Container, RitualSatchelContainer and RitualSatchelScreen.
        assert_occultism_satchel(
            Variant::OccRitualSatchelT2, 4, 9, (176.0, 166.0), (8.0, 84.0, 142.0),
        );
    }

    #[test]
    fn occultism_storage_satchel_uses_thirteen_columns_and_centered_player_slots() {
        // StorageSatchelContainer, AbstractSatchelContainer and SatchelScreen.
        assert_occultism_satchel(
            Variant::OccSatchel, 9, 13, (247.0, 256.0), (44.0, 174.0, 232.0),
        );
    }

    fn assert_occultism_clear_and_refresh(state: &mut State) {
        // StorageControllerGuiBase sends these two empty payloads in this order.
        let Action::SendPair(packets) =
            state.click((227.0, 37.0), 0, false, false, false, false)
        else {
            panic!("Clear Crafting must also refresh the catalog");
        };
        assert_eq!(
            packets,
            [
                ("occultism:clear_crafting_matrix", Vec::<u8>::new()),
                ("occultism:request_stacks", Vec::<u8>::new()),
            ]
        );
    }

    #[test]
    fn occultism_stable_wormhole_reads_block_pos_before_requesting_catalog() {
        // OccultismContainers, StableWormholeContainer and StorageControllerGuiBase.
        let id = Variant::OccStableWormhole.id();
        let pos = [-81, 62, 250];
        let extra = pack_block_pos(pos).to_be_bytes();
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_occultism_open_bounds(id, &extra);
        assert_eq!(state.context_target(), Some(pos));
        for (wire, point) in [(0, (178.0, 18.0)), (1, (85.0, 0.0)), (10, (13.0, 18.0))] {
            assert_eq!(state.incoming_slot(wire), Some(300 + wire));
            assert_eq!(state.slot_position(300 + wire), Some(point));
        }
        assert_eq!(state.incoming_slot(11), Some(9));
        assert_eq!(state.incoming_slot(38), Some(0));
        assert!(matches!(
            state.open_action(),
            Action::Send(OCCULTISM_REQUEST_STACKS_CHANNEL, bytes) if bytes.is_empty()
        ));
        assert_occultism_clear_and_refresh(&mut state);
    }

    #[test]
    fn occultism_storage_remote_distinguishes_curios_offhand_and_locked_inventory_slot() {
        // OccultismContainers, StorageRemoteContainer and StorageRemoteGui.
        let id = Variant::OccStorageRemote.id();
        for (raw, host, locked) in [
            (4, Some(4), Some(4)),
            (17, Some(17), Some(17)),
            (40, Some(504), None),
            (-1, None, None),
        ] {
            let mut extra = Writer::new();
            extra.varint(raw);
            let mut state = State::open(id, &extra.data).unwrap().unwrap();
            assert_occultism_open_bounds(id, &extra.data);
            assert_eq!(state.controller_host_slot(), host, "host {raw}");
            for slot in (0..36).chain([504]) {
                assert_eq!(state.slot_locked(slot), Some(slot) == locked, "host {raw}");
            }
            assert_eq!(state.incoming_slot(11), Some(9));
            assert_eq!(state.incoming_slot(38), Some(0));
            assert_occultism_clear_and_refresh(&mut state);
        }
    }
}
