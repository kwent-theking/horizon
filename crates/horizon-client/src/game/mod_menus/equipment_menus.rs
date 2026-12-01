//! Equipment & backpack menus: Accessories (2), Curios (1), L2Tabs Curios (1),
//! Aether Accessories (1), and Sophisticated Backpacks (2).
//! Dynamically sized inventories can exceed 200 own slots; indices >= 200 are
//! mapped above `EXTRA_OWN_BASE` (10_000) so they never collide with armor/offhand.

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

pub(in crate::game) const EXTRA_OWN_BASE: usize = 10_000;
const MAX_OWN_SLOTS: usize = 4096;
const BACKPACK_COLUMNS: usize = 9;
const BACKPACK_PAGE_SLOTS: usize = BACKPACK_COLUMNS * 7;
const BACKPACK_PREV: [f32; 4] = [178.0, 38.0, 60.0, 15.0];
const BACKPACK_NEXT: [f32; 4] = [178.0, 56.0, 60.0, 15.0];

pub(in crate::game) const fn own_slot_id(i: usize) -> usize {
    if i < 200 {
        300 + i
    } else {
        EXTRA_OWN_BASE + (i - 200)
    }
}

pub(in crate::game) const fn own_slot_index(id: usize) -> Option<usize> {
    if id >= EXTRA_OWN_BASE {
        Some(200 + (id - EXTRA_OWN_BASE))
    } else if id >= 300 && id < 500 {
        Some(id - 300)
    } else {
        None
    }
}

pub(super) const ACCESSORIES_MAIN_CHANNEL: &str = "accessories:main";
pub(super) const CURIOS_SYNC_STACK_CHANNEL: &str = "curios:sync_stack";
pub(super) const CURIOS_GRABBED_ITEM_CHANNEL: &str = "curios:grabbed_item";
pub(super) const CURIOS_SYNC_CURIOS_CHANNEL: &str = "curios:sync_curios";
pub(super) const CURIOS_SYNC_DATA_CHANNEL: &str = "curios:sync_data";
pub(super) const CURIOS_SYNC_MODIFIERS_CHANNEL: &str = "curios:sync_modifiers";
pub(super) const CURIOS_SYNC_RENDER_CHANNEL: &str = "curios:sync_render";
pub(super) const CURIOS_SYNC_ACTIVE_CHANNEL: &str = "curios:sync_active";
pub(super) const CURIOS_BREAK_CHANNEL: &str = "curios:break";
pub(super) const CURIOS_SERVER_PAGE_CHANNEL: &str = "curios:server_page";
pub(super) const CURIOS_SET_ICONS_CHANNEL: &str = "curios:set_icons";
pub(super) const CURIOS_QUICK_MOVE_CHANNEL: &str = "curios:quick_move";
pub(super) const AETHER_GRAB_CHANNEL: &str = "aether:grab_from_accessories_inventory";
pub(super) const SB_BACKPACK_CONTENTS_CHANNEL: &str = "sophisticatedbackpacks:backpack_contents";
pub(super) const SB_SYNC_CLIENT_INFO_CHANNEL: &str = "sophisticatedbackpacks:sync_client_info";

const CURIOS_CLIENT_PAGE_CHANNEL: &str = "curios:client_page";
const CURIOS_TOGGLE_COSMETICS_CHANNEL: &str = "curios:toggle_cosmetics";
const SB_SETTINGS_ACTION_CHANNEL: &str = "sophisticatedcore:sync_container_client_data";

pub(super) const IDS: [&str; 7] = [
    "accessories:original_menu",
    "accessories:experimental_menu",
    "curios:curios_container",
    "l2tabs:curios",
    "aether:accessories",
    "sophisticatedbackpacks:backpack",
    "sophisticatedbackpacks:settings",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    AccessoriesOriginal,
    AccessoriesExperimental,
    Curios,
    L2TabsCurios,
    AetherAccessories,
    SophisticatedBackpack,
    SophisticatedSettings,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "accessories:original_menu" => Self::AccessoriesOriginal,
            "accessories:experimental_menu" => Self::AccessoriesExperimental,
            "curios:curios_container" => Self::Curios,
            "l2tabs:curios" => Self::L2TabsCurios,
            "aether:accessories" => Self::AetherAccessories,
            "sophisticatedbackpacks:backpack" => Self::SophisticatedBackpack,
            "sophisticatedbackpacks:settings" => Self::SophisticatedSettings,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::AccessoriesOriginal => "accessories:original_menu",
            Self::AccessoriesExperimental => "accessories:experimental_menu",
            Self::Curios => "curios:curios_container",
            Self::L2TabsCurios => "l2tabs:curios",
            Self::AetherAccessories => "aether:accessories",
            Self::SophisticatedBackpack => "sophisticatedbackpacks:backpack",
            Self::SophisticatedSettings => "sophisticatedbackpacks:settings",
        }
    }

    pub(super) fn has_player_inv(self) -> bool {
        !matches!(self, Self::SophisticatedSettings)
    }

    fn is_backpack(self) -> bool {
        matches!(
            self,
            Self::SophisticatedBackpack | Self::SophisticatedSettings
        )
    }

    pub(super) fn has_armor(self) -> bool {
        matches!(
            self,
            Self::AccessoriesOriginal | Self::Curios | Self::AetherAccessories
        )
    }

    pub(super) fn has_offhand(self) -> bool {
        matches!(
            self,
            Self::AccessoriesOriginal
                | Self::AccessoriesExperimental
                | Self::Curios
                | Self::AetherAccessories
        )
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::AccessoriesOriginal | Self::AccessoriesExperimental => (240.0, 210.0),
            Self::Curios => (220.0, 176.0),
            Self::L2TabsCurios => (200.0, 216.0),
            Self::AetherAccessories => (176.0, 166.0),
            Self::SophisticatedBackpack | Self::SophisticatedSettings => (246.0, 240.0),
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
    own_slots: usize,
    inv_slots: usize,
    upg_slots: usize,
    target_entity: Option<i32>,
    page: i32,
    backpack_page: usize,
    locked_player_slot: Option<usize>,
    backpack_pos: Option<[i32; 3]>,
    cols_taken: i32,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut target_entity = None;
        let mut page = 0;
        let mut locked_player_slot = None;
        let mut backpack_pos = None;
        let mut inv_slots = 27;
        let mut upg_slots = 0;
        let mut cols_taken = 9;

        let own_slots = match variant {
            Variant::AccessoriesOriginal => {
                let mut added = 0;
                if !extra.is_empty() {
                    if r.bool()? {
                        target_entity = Some(r.varint()?);
                    }
                    added = r.count(MAX_OWN_SLOTS)?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing accessories:original_menu data"));
                    }
                }
                added
            }
            Variant::AccessoriesExperimental => {
                let mut added = 8;
                if !extra.is_empty() {
                    if r.bool()? {
                        target_entity = Some(r.varint()?);
                    }
                    added = r.count(MAX_OWN_SLOTS - 5)?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing accessories:experimental_menu data"));
                    }
                }
                5 + added
            }
            Variant::Curios => {
                if !extra.is_empty() {
                    return Err(Error::new("unexpected extra bytes on curios_container"));
                }
                5 + 8
            }
            Variant::L2TabsCurios => {
                if !extra.is_empty() {
                    page = r.i32()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing l2tabs:curios data"));
                    }
                }
                24
            }
            Variant::AetherAccessories => {
                if !extra.is_empty() {
                    return Err(Error::new("unexpected extra bytes on aether:accessories"));
                }
                5 + 8
            }
            Variant::SophisticatedBackpack | Variant::SophisticatedSettings => {
                if !extra.is_empty() {
                    let ctx_type = r.u8()?;
                    match ctx_type {
                        0 => {
                            backpack_pos = Some(unpack_block_pos(r.i64()?));
                        }
                        1 => {
                            backpack_pos = Some(unpack_block_pos(r.i64()?));
                            let _sub = r.i32()?;
                            let _save = r.bool()?;
                        }
                        2 => {
                            let handler = r.string(32767)?;
                            let _id = r.string(32767)?;
                            let slot = r.i32()?;
                            let _from_inv = r.bool()?;
                            if handler == "main"
                                && let Ok(idx) = usize::try_from(slot)
                                && idx < 36
                            {
                                locked_player_slot = Some(idx);
                            }
                        }
                        3 => {
                            let handler = r.string(32767)?;
                            let _id = r.string(32767)?;
                            let slot = r.i32()?;
                            let _from_inv = r.bool()?;
                            let _sub = r.i32()?;
                            let _save = r.bool()?;
                            if handler == "main"
                                && let Ok(idx) = usize::try_from(slot)
                                && idx < 36
                            {
                                locked_player_slot = Some(idx);
                            }
                        }
                        4 => {
                            target_entity = Some(r.i32()?);
                            let _handler = r.string(32767)?;
                            let _id = r.string(32767)?;
                            let _slot = r.i32()?;
                            let _from_inv = r.bool()?;
                        }
                        5 => {
                            target_entity = Some(r.i32()?);
                            let _handler = r.string(32767)?;
                            let _id = r.string(32767)?;
                            let _slot = r.i32()?;
                            let _from_inv = r.bool()?;
                            let _sub = r.i32()?;
                            let _save = r.bool()?;
                        }
                        other => {
                            return Err(Error::new(format!(
                                "unknown BackpackContext type {other}"
                            )));
                        }
                    }
                    if r.remaining() > 0 && r.bool()? {
                        let _group_id = r.uuid()?;
                        let _rev = r.varlong()?;
                        let _contents_nbt = r.nbt()?;
                        let _display_name = r.nbt()?;
                        inv_slots = r.count(MAX_OWN_SLOTS)?;
                        upg_slots = r.count(MAX_OWN_SLOTS)?;
                        cols_taken = r.varint()?;
                        let _host_nbt = r.nbt()?;
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing SophisticatedBackpacks data"));
                    }
                }
                let total = inv_slots
                    .checked_add(upg_slots)
                    .filter(|&slots| slots <= MAX_OWN_SLOTS)
                    .ok_or_else(|| Error::new("too many backpack slots"))?;
                if variant == Variant::SophisticatedSettings {
                    inv_slots
                } else {
                    total
                }
            }
        };

        Ok(Self {
            variant,
            own_slots,
            inv_slots,
            upg_slots,
            target_entity,
            page,
            backpack_page: 0,
            locked_player_slot,
            backpack_pos,
            cols_taken,
        })
    }

    pub(super) fn slot_count(&self) -> usize {
        self.own_slots
    }

    pub(super) fn hides_inventory(&self) -> bool {
        !self.variant.has_player_inv()
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        let fixed_non_own = match self.variant {
            Variant::AccessoriesOriginal => 41,
            Variant::AccessoriesExperimental => 37,
            Variant::Curios => 41,
            Variant::L2TabsCurios => 36,
            Variant::AetherAccessories => 41,
            Variant::SophisticatedBackpack => 36,
            Variant::SophisticatedSettings => 0,
        };
        let dynamic_total = count.checked_sub(fixed_non_own)?;
        if dynamic_total > MAX_OWN_SLOTS {
            return None;
        }
        self.own_slots = match self.variant {
            Variant::AccessoriesOriginal
            | Variant::L2TabsCurios
            | Variant::SophisticatedSettings => dynamic_total,
            Variant::AccessoriesExperimental | Variant::Curios | Variant::AetherAccessories => {
                if dynamic_total < 5 {
                    return None;
                }
                dynamic_total
            }
            Variant::SophisticatedBackpack => {
                self.upg_slots = self.upg_slots.min(dynamic_total);
                self.inv_slots = dynamic_total - self.upg_slots;
                dynamic_total
            }
        };
        self.backpack_page = self.backpack_page.min(self.backpack_last_page());
        Some(self.own_slots)
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.own_slots
            + match self.variant {
                Variant::AccessoriesOriginal | Variant::Curios | Variant::AetherAccessories => 41,
                Variant::AccessoriesExperimental => 37,
                Variant::L2TabsCurios | Variant::SophisticatedBackpack => 36,
                Variant::SophisticatedSettings => 0,
            }
    }

    pub(super) fn filter_slots(&self, slots: &mut Vec<usize>) {
        if self.variant.is_backpack() {
            let visible = self.backpack_visible();
            slots.retain(|&slot| own_slot_index(slot).is_none_or(|own| visible.contains(&own)));
        }
        if !self.variant.has_player_inv() {
            slots.retain(|&s| own_slot_index(s).is_some());
            return;
        }
        if self.variant.has_armor() {
            for armor in 500..=503 {
                if !slots.contains(&armor) {
                    slots.push(armor);
                }
            }
        }
        if self.variant.has_offhand() && !slots.contains(&504) {
            slots.push(504);
        }
    }

    fn backpack_last_page(&self) -> usize {
        self.own_slots.saturating_sub(1) / BACKPACK_PAGE_SLOTS
    }

    fn backpack_visible(&self) -> std::ops::Range<usize> {
        let first = self.backpack_page * BACKPACK_PAGE_SLOTS;
        first..(first + BACKPACK_PAGE_SLOTS).min(self.own_slots)
    }

    pub(super) fn slot_locked(&self, internal: usize) -> bool {
        self.locked_player_slot == Some(internal)
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        match self.variant {
            Variant::AccessoriesOriginal => match wire {
                0..4 => Some(503 - wire),
                4..31 => Some(9 + (wire - 4)),
                31..40 => Some(wire - 31),
                40 => Some(504),
                w => {
                    let o = w - 41;
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            },
            Variant::AccessoriesExperimental => match wire {
                0..5 => Some(own_slot_id(wire)),
                5..32 => Some(9 + (wire - 5)),
                32..41 => Some(wire - 32),
                41 => Some(504),
                w => {
                    let o = 5 + (w - 42);
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            },
            Variant::Curios => match wire {
                0..5 => Some(own_slot_id(wire)),
                5..9 => Some(503 - (wire - 5)),
                9..36 => Some(wire),
                36..45 => Some(wire - 36),
                45 => Some(504),
                w => {
                    let o = 5 + (w - 46);
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            },
            Variant::L2TabsCurios => {
                if wire < 27 {
                    Some(9 + wire)
                } else if wire < 36 {
                    Some(wire - 27)
                } else {
                    let o = wire - 36;
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            }
            Variant::AetherAccessories => {
                let n = self.own_slots.saturating_sub(5);
                if wire < 5 + n {
                    Some(own_slot_id(wire))
                } else if wire < 9 + n {
                    Some(503 - (wire - (5 + n)))
                } else if wire < 36 + n {
                    Some(9 + (wire - (9 + n)))
                } else if wire < 45 + n {
                    Some(wire - (36 + n))
                } else if wire == 45 + n {
                    Some(504)
                } else {
                    None
                }
            }
            Variant::SophisticatedBackpack => {
                if wire < self.inv_slots {
                    Some(own_slot_id(wire))
                } else if wire < self.inv_slots + 27 {
                    Some(9 + (wire - self.inv_slots))
                } else if wire < self.inv_slots + 36 {
                    Some(wire - (self.inv_slots + 27))
                } else {
                    let u = wire - (self.inv_slots + 36);
                    let own = self.inv_slots + u;
                    (own < self.own_slots).then_some(own_slot_id(own))
                }
            }
            Variant::SophisticatedSettings => (wire < self.own_slots).then_some(own_slot_id(wire)),
        }
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if (500..=503).contains(&slot) && self.variant.has_armor() {
            let idx = 503 - slot;
            return Some(match self.variant {
                Variant::AetherAccessories => (59.0, 8.0 + idx as f32 * 18.0),
                Variant::Curios | Variant::AccessoriesOriginal => (8.0, 8.0 + idx as f32 * 18.0),
                _ => return None,
            });
        }
        if slot == 504 && self.variant.has_offhand() {
            return Some(match self.variant {
                Variant::AetherAccessories => (116.0, 62.0),
                Variant::Curios => (77.0, 62.0),
                _ => (77.0, 62.0),
            });
        }
        if (0..36).contains(&slot) && self.variant.has_player_inv() {
            let (_, h) = self.variant.size();
            let (px, my, hy) = match self.variant {
                Variant::AetherAccessories => (8.0, 84.0, 142.0),
                _ => (8.0, h - 82.0, h - 24.0),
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
        let own = own_slot_index(slot)?;
        if own >= self.own_slots {
            return None;
        }
        if self.variant.is_backpack() {
            let visible = self.backpack_visible();
            if !visible.contains(&own) {
                return None;
            }
            let i = own - visible.start;
            return Some((
                8.0 + (i % BACKPACK_COLUMNS) as f32 * 18.0,
                18.0 + (i / BACKPACK_COLUMNS) as f32 * 18.0,
            ));
        }
        if self.variant == Variant::AetherAccessories {
            return match own {
                0 => Some((154.0, 28.0)),
                1..=4 => {
                    let i = own - 1;
                    Some((116.0 + (i % 2) as f32 * 18.0, 18.0 + (i / 2) as f32 * 18.0))
                }
                5 => Some((77.0, 8.0)),
                6 => Some((77.0, 26.0)),
                7 => Some((77.0, 44.0)),
                8 => Some((95.0, 8.0)),
                9 => Some((95.0, 26.0)),
                10 => Some((95.0, 44.0)),
                11 => Some((77.0, 62.0)),
                12 => Some((95.0, 62.0)),
                _ => Some((
                    134.0 + ((own - 13) % 4) as f32 * 18.0,
                    8.0 + ((own - 13) / 4) as f32 * 18.0,
                )),
            };
        }
        Some((
            8.0 + (own % 9) as f32 * 18.0,
            18.0 + (own / 9) as f32 * 18.0,
        ))
    }

    pub(super) fn payload(
        &mut self,
        channel: &str,
        bytes: &[u8],
        active_window: i32,
    ) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            ACCESSORIES_MAIN_CHANNEL => {
                let _ = r.rest();
                Ok(true)
            }
            CURIOS_SYNC_STACK_CHANNEL => {
                let _entity = r.i32()?;
                let _id = r.string(32767)?;
                let _slot = r.i32()?;
                let _stack = decode_slot_767(&mut r)?;
                let _handler = r.i32()?;
                let _tag = r.nbt()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:sync_stack bytes"));
                }
                Ok(true)
            }
            CURIOS_GRABBED_ITEM_CHANNEL | AETHER_GRAB_CHANNEL => {
                let _ = decode_slot_767(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing grab item bytes"));
                }
                Ok(true)
            }
            CURIOS_SYNC_CURIOS_CHANNEL | CURIOS_SYNC_MODIFIERS_CHANNEL => {
                let _entity = r.i32()?;
                let count = r.count(r.remaining())?;
                for _ in 0..count {
                    let _id = r.string(32767)?;
                    let _tag = r.nbt()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios sync list bytes"));
                }
                Ok(true)
            }
            CURIOS_SYNC_DATA_CHANNEL => {
                let _tag = r.nbt()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:sync_data bytes"));
                }
                Ok(true)
            }
            CURIOS_SYNC_RENDER_CHANNEL | CURIOS_SYNC_ACTIVE_CHANNEL => {
                let _entity = r.i32()?;
                let _id = r.string(32767)?;
                let _slot = r.i32()?;
                let _val = r.bool()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios flag sync bytes"));
                }
                Ok(true)
            }
            CURIOS_BREAK_CHANNEL => {
                let _entity = r.i32()?;
                let _id = r.string(32767)?;
                let _slot = r.i32()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:break bytes"));
                }
                Ok(true)
            }
            CURIOS_SERVER_PAGE_CHANNEL if self.variant == Variant::Curios => {
                let window = r.i32()?;
                let page = r.i32()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:server_page bytes"));
                }
                if window != active_window {
                    return Ok(false);
                }
                self.page = page;
                Ok(true)
            }
            CURIOS_SET_ICONS_CHANNEL => {
                let count = r.count(r.remaining())?;
                for _ in 0..count {
                    let _id = r.string(32767)?;
                    let _icon = r.string(32767)?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:set_icons bytes"));
                }
                Ok(true)
            }
            CURIOS_QUICK_MOVE_CHANNEL => {
                let _window = r.i32()?;
                let _idx = r.i32()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:quick_move bytes"));
                }
                Ok(true)
            }
            SB_BACKPACK_CONTENTS_CHANNEL => {
                let _uuid = r.uuid()?;
                if r.bool()? {
                    let _tag = r.nbt()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing sophisticatedbackpacks:backpack_contents",
                    ));
                }
                Ok(true)
            }
            SB_SYNC_CLIENT_INFO_CHANNEL => {
                let _slot = r.i32()?;
                if r.bool()? {
                    let _tag = r.nbt()?;
                }
                self.cols_taken = r.i32()?;
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing sophisticatedbackpacks:sync_client_info",
                    ));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::Curios => &[
                ("prev", "Prev"),
                ("next", "Next"),
                ("cosmetics", "Cosmetics"),
            ],
            Variant::L2TabsCurios => &[("prev", "Prev"), ("next", "Next")],
            Variant::SophisticatedBackpack => &[("settings", "Settings")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 68.0, 18.0 + idx as f32 * 18.0, 60.0, 15.0]
    }

    fn controls(&self) -> impl Iterator<Item = (&'static str, &'static str, [f32; 4], bool)> {
        let last = self.backpack_last_page();
        let has_pages = self.variant.is_backpack() && last > 0;
        self.buttons()
            .iter()
            .enumerate()
            .map(move |(idx, &(id, label))| (id, label, self.button_rect(idx), true))
            .chain(
                [
                    (
                        "backpack-prev",
                        "Prev",
                        BACKPACK_PREV,
                        self.backpack_page > 0,
                    ),
                    (
                        "backpack-next",
                        "Next",
                        BACKPACK_NEXT,
                        self.backpack_page < last,
                    ),
                ]
                .into_iter()
                .filter(move |_| has_pages),
            )
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8, container_id: i32) -> Action {
        if button != 0 {
            return Action::Ignored;
        }
        if self.variant.is_backpack() && self.backpack_last_page() > 0 {
            if contains(BACKPACK_PREV, point) {
                self.backpack_page = self.backpack_page.saturating_sub(1);
                return Action::Consumed;
            }
            if contains(BACKPACK_NEXT, point) {
                self.backpack_page = (self.backpack_page + 1).min(self.backpack_last_page());
                return Action::Consumed;
            }
        }
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                return match (self.variant, act) {
                    (Variant::Curios, "prev") | (Variant::Curios, "next") => {
                        let mut w = Writer::new();
                        w.i32(container_id);
                        w.bool(act == "next");
                        Action::Send(CURIOS_CLIENT_PAGE_CHANNEL, w.data)
                    }
                    (Variant::Curios, "cosmetics") => {
                        let mut w = Writer::new();
                        w.i32(container_id);
                        Action::Send(CURIOS_TOGGLE_COSMETICS_CHANNEL, w.data)
                    }
                    (Variant::L2TabsCurios, "prev") => Action::Button(1),
                    (Variant::L2TabsCurios, "next") => Action::Button(2),
                    (Variant::SophisticatedBackpack, "settings") => {
                        let mut w = Writer::new();
                        w.bool(true);
                        w.nbt(&Tag::compound([(
                            "action",
                            Tag::String("openSettings".into()),
                        )]));
                        Action::Send(SB_SETTINGS_ACTION_CHANNEL, w.data)
                    }
                    _ => Action::Ignored,
                };
            }
        }
        Action::Ignored
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "own_slots": self.own_slots,
            "page": self.page,
            "target_entity": self.target_entity,
            "backpack_pos": self.backpack_pos,
            "cols_taken": self.cols_taken,
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        self.controls()
            .map(|(id, label, [x, y, w, h], enabled)| Node {
                id: format!("{}-{id}", self.variant.id()),
                kind: Kind::Button,
                label: Some(label.to_owned()),
                rect: [ox + x, oy + y, w, h],
                enabled,
            })
            .collect()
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
        let point = (cursor.0 - ox, cursor.1 - oy);
        for (_, label, rect @ [x, y, bw, bh], enabled) in self.controls() {
            let fill = if enabled && contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            let color = if enabled { 0xff202020 } else { 0xff606060 };
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, color, false);
        }
    }
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    let mut w = Writer::new();
    match Variant::from_id(id)? {
        Variant::AccessoriesOriginal | Variant::AccessoriesExperimental => {
            w.bool(false);
            w.varint(8);
        }
        Variant::L2TabsCurios => w.i32(0),
        Variant::SophisticatedBackpack | Variant::SophisticatedSettings => {
            w.u8(2);
            w.string("main");
            w.string("");
            w.i32(4);
            w.bool(false);
            w.bool(false);
        }
        Variant::Curios | Variant::AetherAccessories => {}
    }
    Some(w.data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

    fn linked_backpack_extra(inventory: i32, upgrades: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(0); // Block context.
        w.i64(pack_block_pos([10, 64, 10]));
        w.bool(true); // Linked storage snapshot.
        w.uuid(0x99);
        w.varlong(1);
        w.nbt(&Tag::End);
        w.nbt(&Tag::String("Pack".into()));
        w.varint(inventory);
        w.varint(upgrades);
        w.varint(9);
        w.nbt(&Tag::End);
        w.data
    }

    #[test]
    fn rejects_excess_equipment_slots_before_resizing() {
        for (id, count) in [
            ("accessories:original_menu", 4097),
            ("accessories:original_menu", -1),
            ("accessories:experimental_menu", 4092),
        ] {
            let mut w = Writer::new();
            w.bool(false);
            w.varint(count);
            assert!(State::open(id, &w.data).unwrap().is_err());
        }
        let id = "sophisticatedbackpacks:backpack";
        assert!(
            State::open(id, &linked_backpack_extra(4096, 1))
                .unwrap()
                .is_err()
        );
        let mut state = State::open(id, &linked_backpack_extra(4095, 1))
            .unwrap()
            .unwrap();
        assert_eq!(state.slot_count(), MAX_OWN_SLOTS);
        assert_eq!(state.sync_contents_count(MAX_OWN_SLOTS + 37), None);
        assert_eq!(state.slot_count(), MAX_OWN_SLOTS);
    }

    #[test]
    fn pages_keep_backpack_and_player_slots_separate() {
        let id = "sophisticatedbackpacks:backpack";
        let mut state = State::open(id, &linked_backpack_extra(210, 4))
            .unwrap()
            .unwrap();
        let player_top = state.slot_position(9).unwrap().1;
        let all_slots = (0..36)
            .chain((0..state.slot_count()).map(own_slot_id))
            .collect::<Vec<_>>();
        let mut seen = Vec::new();
        for page in 0..=state.backpack_last_page() {
            let mut visible = all_slots.clone();
            state.filter_slots(&mut visible);
            assert!(visible.starts_with(&(0..36).collect::<Vec<_>>()));
            for slot in visible.into_iter().skip(36) {
                let (x, y) = state.slot_position(slot).unwrap();
                assert!(y + 16.0 <= player_top);
                assert!(x + 16.0 <= BACKPACK_NEXT[0]);
                seen.push(slot);
            }
            let [x, y, _, _] = BACKPACK_NEXT;
            assert!(matches!(
                state.click((x + 1.0, y + 1.0), 0, 1),
                Action::Consumed
            ));
            assert_eq!(
                state.backpack_page,
                (page + 1).min(state.backpack_last_page())
            );
        }
        assert_eq!(seen, all_slots[36..]);
        assert_eq!(state.incoming_slot(209), Some(own_slot_id(209)));
        assert_eq!(state.incoming_slot(248), Some(own_slot_id(212)));
        assert_eq!(state.sync_contents_count(36 + 58), Some(58));
        assert_eq!(state.backpack_page, 0);
        assert_eq!(state.slot_position(own_slot_id(0)), Some((8.0, 18.0)));
    }

    #[test]
    fn opens_all_seven_equipment_menus_and_handles_over_200_slots() {
        assert_eq!(IDS.len(), 7);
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

        // >200 own slots in Accessories via EXTRA_OWN_BASE
        let mut acc_extra = Writer::new();
        acc_extra.bool(true);
        acc_extra.varint(7);
        acc_extra.varint(240);
        let acc = State::open("accessories:experimental_menu", &acc_extra.data)
            .unwrap()
            .unwrap();
        assert_eq!(acc.own_slots, 245);
        assert_eq!(own_slot_id(0), 300);
        assert_eq!(own_slot_id(199), 499);
        assert_eq!(own_slot_id(200), EXTRA_OWN_BASE);
        assert_eq!(own_slot_id(244), EXTRA_OWN_BASE + 44);
        assert_eq!(own_slot_index(EXTRA_OWN_BASE + 44), Some(244));
        assert_eq!(acc.incoming_slot(41), Some(504));
        assert_eq!(acc.incoming_slot(42 + (244 - 5)), Some(EXTRA_OWN_BASE + 44));

        // SophisticatedBackpacks block context + LinkedStorageSnapshot
        let bp = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(54, 4),
        )
        .unwrap()
        .unwrap();
        assert_eq!(bp.own_slots, 58);
        let id = "sophisticatedbackpacks:backpack";
        let mut held = State::open(id, &fixture_extra(id).unwrap())
            .unwrap()
            .unwrap();
        assert!(held.slot_locked(4));
        assert!(!held.slot_locked(3));
        let [x, y, _, _] = held.button_rect(0);
        let Action::Send(channel, bytes) = held.click((x + 2.0, y + 2.0), 0, 1) else {
            panic!("expected backpack settings action");
        };
        assert_eq!(channel, SB_SETTINGS_ACTION_CHANNEL);
        let mut settings = Reader::new(&bytes);
        assert!(settings.bool().unwrap());
        assert_eq!(
            settings.nbt().unwrap().get("action"),
            Some(&Tag::String("openSettings".into()))
        );
        assert_eq!(settings.remaining(), 0);

        // Curios S->C page & icons & C->S button
        let mut cur = State::open("curios:curios_container", &[])
            .unwrap()
            .unwrap();
        let mut pg = Writer::new();
        pg.i32(1);
        pg.i32(2);
        assert!(
            !cur.payload(CURIOS_SERVER_PAGE_CHANNEL, &pg.data, 3)
                .unwrap()
        );
        assert_eq!(cur.page, 0);
        assert!(
            cur.payload(CURIOS_SERVER_PAGE_CHANNEL, &pg.data, 1)
                .unwrap()
        );
        assert_eq!(cur.page, 2);
        let mut trailing = pg.data;
        trailing.push(0);
        assert!(
            cur.payload(CURIOS_SERVER_PAGE_CHANNEL, &trailing, 1)
                .is_err()
        );
        assert_eq!(cur.page, 2);

        let r = cur.button_rect(1);
        let Action::Send(ch, _) = cur.click((r[0] + 2.0, r[1] + 2.0), 0, 1) else {
            panic!("expected curios:page");
        };
        assert_eq!(ch, CURIOS_CLIENT_PAGE_CHANNEL);

        assert!(
            State::open("curios:curios_container", &[1])
                .unwrap()
                .is_err()
        );
    }
}
