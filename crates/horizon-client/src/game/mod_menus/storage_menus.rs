//! Storage-mod menus: Tom's Simple Storage (8), Ars Nouveau Storage Lectern (1),
//! and Occultism Storage & Satchels (10).

use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::decode_slot_767,
};
use horizon_world::nbt::Tag;
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

pub(super) const TOMS_DATA_CHANNEL: &str = "toms_storage:data";
pub(super) const ARS_STORAGE_S2C_CHANNEL: &str = "ars_nouveau:server_to_client_storage";
pub(super) const ARS_UPDATE_STORAGE_CHANNEL: &str = "ars_nouveau:update_storage_packet";
pub(super) const ARS_TERMINAL_SETTINGS_CHANNEL: &str = "ars_nouveau:terminal_settings";
pub(super) const OCCULTISM_UPDATE_STACKS_CHANNEL: &str = "occultism:update_stacks";
pub(super) const OCCULTISM_LINKED_MACHINES_CHANNEL: &str = "occultism:update_linked_machines";
pub(super) const OCCULTISM_MOUSE_HELD_CHANNEL: &str = "occultism:update_mouse_held_item";

const ARS_SEARCH_CHANNEL: &str = "ars_nouveau:storage_search_packet";
const OCCULTISM_FILTER_MODE_CHANNEL: &str = "occultism:set_filter_mode";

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

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::TomsStorageTerminal => (196.0, 202.0),
            Self::TomsCraftingTerminal => (196.0, 256.0),
            Self::TomsFilingCabinet => (176.0, 203.0),
            Self::ArsStorageLectern => (202.0, 244.0),
            Self::OccStorageController | Self::OccStableWormhole | Self::OccStorageRemote => {
                (224.0, 150.0)
            }
            Self::OccSpiritTransporter => (176.0, 222.0),
            Self::OccOtherworldButcher => (176.0, 193.0),
            Self::OccSatchel => (248.0, 256.0),
            _ => (176.0, 166.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
    Button(i32),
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
    scroll_row: i32,
    storage_tabs: Vec<String>,
    stored_total: i64,
    used_types: i32,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut pos = None;
        let mut entity_id = None;
        let mut locked_player_slot = None;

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
            Variant::OccStorageController
            | Variant::OccStableWormhole
            | Variant::OccOtherworldMiner
            | Variant::OccOtherworldButcher => {
                if !extra.is_empty() {
                    pos = Some(unpack_block_pos(r.i64()?));
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing Occultism BlockPos menu data"));
                    }
                }
            }
            Variant::OccStorageRemote => {
                if !extra.is_empty() {
                    let s = r.varint()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing storage_remote extra data"));
                    }
                    if let Ok(idx) = usize::try_from(s)
                        && idx < 36
                    {
                        locked_player_slot = Some(idx);
                    }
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
                if !extra.is_empty() {
                    let s = r.varint()?;
                    let _uuid = r.uuid()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing Occultism satchel extra data"));
                    }
                    if let Ok(idx) = usize::try_from(s)
                        && idx < 36
                    {
                        locked_player_slot = Some(idx);
                    }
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
            scroll_row: 0,
            storage_tabs: Vec::new(),
            stored_total: 0,
            used_types: 0,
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
        }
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
                | Variant::OccStorageRemote => (56.0, 61.0, 119.0),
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

    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            TOMS_DATA_CHANNEL => {
                let tag = r.nbt()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing toms_storage:data bytes"));
                }
                if let Some(Tag::String(s)) = tag.get("s") {
                    self.search = s.to_string_lossy();
                }
                Ok(true)
            }
            ARS_STORAGE_S2C_CHANNEL => {
                self.search = r.string(32767)?;
                let tabs = r.count(r.remaining())?;
                self.storage_tabs.clear();
                for _ in 0..tabs {
                    self.storage_tabs.push(r.string(32767)?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars server_to_client_storage bytes"));
                }
                Ok(true)
            }
            ARS_UPDATE_STORAGE_CHANNEL => {
                let count = r.count(r.remaining())?;
                self.used_types = count as i32;
                for _ in 0..count {
                    if r.bool()? {
                        let _ = decode_slot_767(&mut r)?;
                    }
                    let _qty = r.varint()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars update_storage_packet bytes"));
                }
                Ok(true)
            }
            ARS_TERMINAL_SETTINGS_CHANNEL => {
                if r.bool()? {
                    let _ctrl = r.i32()?;
                    let _rev = r.bool()?;
                    let _sort = r.i32()?;
                    let _search = r.i32()?;
                    let _exp = r.bool()?;
                }
                if r.bool()? {
                    let _tab = r.string(32767)?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ars terminal_settings bytes"));
                }
                Ok(true)
            }
            OCCULTISM_UPDATE_STACKS_CHANNEL => {
                self.used_types = r.varint()?;
                self.stored_total = r.varlong()?;
                let _max_types = r.varint()?;
                let _max_total = r.varlong()?;
                let _compressed = r.byte_array(1_048_576)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing occultism update_stacks bytes"));
                }
                Ok(true)
            }
            OCCULTISM_LINKED_MACHINES_CHANNEL => {
                let _count = r.i32()?;
                let _ = r.rest();
                Ok(true)
            }
            OCCULTISM_MOUSE_HELD_CHANNEL => {
                let _ = decode_slot_767(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing occultism update_mouse_held_item bytes",
                    ));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    fn has_search_field(&self) -> bool {
        matches!(
            self.variant,
            Variant::TomsStorageTerminal
                | Variant::TomsCraftingTerminal
                | Variant::ArsStorageLectern
        )
    }

    fn search_rect(&self) -> [f32; 4] {
        [80.0, 4.0, 100.0, 12.0]
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::TomsCraftingTerminal => &[("clear", "Clear"), ("poly", "Polymorph")],
            Variant::TomsItemFilter => &[("nbt", "NBT"), ("allow", "Allow/Deny")],
            Variant::TomsTagItemFilter => &[("allow", "Allow/Deny")],
            Variant::TomsInventoryConfigurator => &[("priority", "Priority"), ("side", "Side")],
            Variant::TomsFilingCabinet => &[("up", "Up"), ("down", "Down")],
            Variant::ArsStorageLectern => &[("clear", "Clear")],
            Variant::OccSpiritTransporter => &[("mode", "Mode")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 72.0, 20.0 + idx as f32 * 18.0, 64.0, 15.0]
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Action {
        if button != 0 {
            return Action::Ignored;
        }
        if self.has_search_field() && contains(self.search_rect(), point) {
            self.focused = true;
            return Action::Consumed;
        }
        self.focused = false;
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                return match (self.variant, act) {
                    (Variant::TomsCraftingTerminal, "clear") => Action::Button(0),
                    (Variant::TomsCraftingTerminal, "poly") => Action::Button(1),
                    (Variant::TomsItemFilter, "nbt") => {
                        Action::Button(i32::from(self.data[0] == 0))
                    }
                    (Variant::TomsItemFilter, "allow") => {
                        Action::Button(2 | i32::from(self.data[1] == 0))
                    }
                    (Variant::TomsTagItemFilter, "allow") => {
                        Action::Button(i32::from(self.data[0] == 0))
                    }
                    (Variant::TomsInventoryConfigurator, "priority") => Action::Button(0),
                    (Variant::TomsInventoryConfigurator, "side") => Action::Button(3),
                    (Variant::TomsFilingCabinet, "up") => {
                        self.scroll_row = (self.scroll_row - 1).max(0);
                        Action::Button(self.scroll_row)
                    }
                    (Variant::TomsFilingCabinet, "down") => {
                        self.scroll_row += 1;
                        Action::Button(self.scroll_row)
                    }
                    (Variant::ArsStorageLectern, "clear") => Action::Button(0),
                    (Variant::OccSpiritTransporter, "mode") => {
                        self.blacklist = !self.blacklist;
                        let mut w = Writer::new();
                        w.bool(self.blacklist);
                        w.i32(self.entity_id.unwrap_or(0));
                        Action::Send(OCCULTISM_FILTER_MODE_CHANNEL, w.data)
                    }
                    _ => Action::Consumed,
                };
            }
        }
        Action::Ignored
    }

    pub(super) fn push_text(&mut self, text: &str) -> Action {
        if !self.focused || !self.has_search_field() {
            return Action::Ignored;
        }
        for ch in text.chars().filter(|c| !c.is_control()) {
            if self.search.len() < 128 {
                self.search.push(ch);
            }
        }
        self.send_search()
    }

    pub(super) fn key(&mut self, key: KeyCode) -> (bool, Action) {
        if !self.focused {
            return (false, Action::Ignored);
        }
        match key {
            KeyCode::Backspace => {
                self.search.pop();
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

    fn send_search(&self) -> Action {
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
            "used_types": self.used_types,
            "stored_total": self.stored_total,
            "tabs": self.storage_tabs,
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

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

    fn extra_for(v: Variant) -> Vec<u8> {
        let mut w = Writer::new();
        match v {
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
        w.data
    }

    #[test]
    fn opens_all_nineteen_storage_menus_and_checks_codecs() {
        assert_eq!(IDS.len(), 19);
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            let st = State::open(id, &extra_for(v)).unwrap().unwrap();
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert!(st.slot_position(internal).is_some());
                }
            }
            let _ = st.nodes((0.0, 0.0));
            let _ = st.status();
        }

        // Tom's Inventory Configurator includes offhand 504
        let mut cfg = State::open("toms_storage:inventory_configurator", &[])
            .unwrap()
            .unwrap();
        let mut shown = vec![0];
        cfg.filter_slots(&mut shown);
        assert!(shown.contains(&504));

        // Tom's Terminal Tag::String search S->C and C->S round-trip
        let mut term = State::open("toms_storage:crafting_terminal", &[])
            .unwrap()
            .unwrap();
        let search_tag = Tag::compound([("s", Tag::String("iron".into()))]);
        let mut pw = Writer::new();
        pw.nbt(&search_tag);
        assert!(term.payload(TOMS_DATA_CHANNEL, &pw.data).unwrap());
        assert_eq!(term.search, "iron");
        let sr = term.search_rect();
        assert!(matches!(
            term.click((sr[0] + 2.0, sr[1] + 2.0), 0),
            Action::Consumed
        ));
        let Action::Send(ch, out_bytes) = term.push_text("_ingot") else {
            panic!("expected toms_storage:data search update");
        };
        assert_eq!(ch, TOMS_DATA_CHANNEL);
        assert!(term.payload(TOMS_DATA_CHANNEL, &out_bytes).unwrap());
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
        assert!(ars.payload(ARS_STORAGE_S2C_CHANNEL, &s2c.data).unwrap());
        assert_eq!(ars.storage_tabs, vec!["Main".to_owned()]);

        // Occultism spirit: player (0..36) before own (36..)
        let spr = State::open("occultism:spirit", &extra_for(Variant::OccSpirit))
            .unwrap()
            .unwrap();
        assert_eq!(spr.incoming_slot(0), Some(9));
        assert_eq!(spr.incoming_slot(36), Some(300));

        assert!(State::open("occultism:satchel", &[1]).unwrap().is_err());
    }
}
