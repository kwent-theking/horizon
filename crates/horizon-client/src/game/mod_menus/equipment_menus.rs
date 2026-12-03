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
    item::{Stack, decode_slot_767},
};
use horizon_world::nbt::{JavaString, Tag};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use winit::keyboard::KeyCode;

pub(in crate::game) const EXTRA_OWN_BASE: usize = 10_000;
const MAX_OWN_SLOTS: usize = 4096;
const BACKPACK_COLUMNS: usize = 9;
const BACKPACK_PAGE_SLOTS: usize = BACKPACK_COLUMNS * 7;
const BACKPACK_PREV: [f32; 4] = [178.0, 178.0, 60.0, 15.0];
const BACKPACK_NEXT: [f32; 4] = [178.0, 196.0, 60.0, 15.0];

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
pub(super) const SB_SYNC_CONTAINER_STACKS_CHANNEL: &str = "sophisticatedcore:sync_container_stacks";
const CURIOS_TOGGLE_RENDER_CHANNEL: &str = "curios:toggle_render";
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
            Self::AccessoriesOriginal | Self::AccessoriesExperimental => (370.0, 240.0),
            Self::Curios => (246.0, 210.0),
            Self::L2TabsCurios => (246.0, 216.0),
            Self::AetherAccessories => (470.0, 240.0),
            Self::SophisticatedBackpack | Self::SophisticatedSettings => (390.0, 270.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
    SendMany(Vec<(&'static str, Vec<u8>)>),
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
    backpack_host: Option<usize>,
    backpack_subslot: Option<usize>,
    backpack_host_entity: Option<i32>,
    backpack_provider: Option<(String, String, i32)>,
    cols_taken: i32,
    cursor_update: Option<Option<Stack>>,
    contents_update: Option<(i32, Vec<Option<Stack>>, Option<Stack>)>,
    curio_tags: BTreeMap<String, Tag>,
    render_flags: BTreeMap<(String, i32), bool>,
    active_flags: BTreeMap<(String, i32), bool>,
    icons: BTreeMap<String, String>,
    render_page: usize,
    backpack_contents: BTreeMap<u128, Tag>,
    backpack_contents_sizes: BTreeMap<u128, usize>,
    client_info: Option<Tag>,
    settings_category: &'static str,
    selected_settings: BTreeMap<&'static str, BTreeSet<usize>>,
    sort_by: usize,
    selected_upgrade: usize,
    upgrade_enabled: BTreeMap<usize, bool>,
    accessory_holder: Option<Tag>,
    accessory_containers: BTreeMap<String, Tag>,
    accessory_properties: BTreeMap<String, Tag>,
    accessory_dirty_items: BTreeMap<String, Vec<u8>>,
    accessory_dirty_cosmetics: BTreeMap<String, Vec<u8>>,
    edit_property: Option<String>,
    edit_text: String,
    main_settings: BTreeMap<String, bool>,
    memory_ignore_nbt: bool,
    settings_slot: usize,
    settings_colors: BTreeMap<&'static str, i32>,
    display_settings: Option<Tag>,
    upgrade_items: BTreeMap<usize, Tag>,
    filter_parent: usize,
    backpack_uuid: Option<u128>,
    backpack_contents_uuid: Option<u128>,
    accessory_slot_types: BTreeMap<String, Value>,
    accessory_groups: BTreeMap<String, (i32, Vec<String>, String)>,
    accessory_entity_slots: BTreeMap<String, Vec<String>>,
    accessory_extra_properties: BTreeMap<String, [bool; 4]>,
    unique_groups: BTreeSet<String>,
    group_page: usize,
    upgrade_recipes: Vec<(i32, String, Stack)>,
    recipe_page: usize,
    command_template: usize,
    command_error: Option<String>,
    curio_stacks: BTreeMap<(String, i32, i32), Option<Stack>>,
    curio_stack_tags: BTreeMap<(String, i32, i32), Tag>,
    curio_registry: Option<Tag>,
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
        let mut backpack_host = None;
        let mut backpack_subslot = None;
        let mut backpack_host_entity = None;
        let mut backpack_provider = None;
        let mut inv_slots = 27;
        let mut upg_slots = 0;
        let mut cols_taken = 0;
        let mut opening_contents = None;
        let mut backpack_uuid = None;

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
                    let ctx_type = r.i16()?;
                    match ctx_type {
                        0 => {
                            backpack_pos = Some(unpack_block_pos(r.i64()?));
                        }
                        1 => {
                            backpack_pos = Some(unpack_block_pos(r.i64()?));
                            let sub = r.i32()?;
                            backpack_subslot = Some(
                                usize::try_from(sub)
                                    .ok()
                                    .filter(|slot| *slot < MAX_OWN_SLOTS)
                                    .ok_or_else(|| Error::new("invalid sub-backpack slot"))?,
                            );
                            let _save = r.bool()?;
                        }
                        2 => {
                            let handler = r.string(32767)?;
                            let provider_id = r.string(32767)?;
                            let slot = r.i32()?;
                            backpack_provider = Some((handler.clone(), provider_id, slot));
                            let _from_inv = r.bool()?;
                            backpack_host = Self::backpack_handler_slot(&handler, slot);
                            if handler == "main"
                                && let Ok(idx) = usize::try_from(slot)
                                && idx < 36
                            {
                                locked_player_slot = Some(idx);
                            }
                        }
                        3 => {
                            let handler = r.string(32767)?;
                            let provider_id = r.string(32767)?;
                            let slot = r.i32()?;
                            backpack_provider = Some((handler.clone(), provider_id, slot));
                            let _from_inv = r.bool()?;
                            let sub = r.i32()?;
                            backpack_subslot = Some(
                                usize::try_from(sub)
                                    .ok()
                                    .filter(|slot| *slot < MAX_OWN_SLOTS)
                                    .ok_or_else(|| Error::new("invalid sub-backpack slot"))?,
                            );
                            let _save = r.bool()?;
                            backpack_host = Self::backpack_handler_slot(&handler, slot);
                            if handler == "main"
                                && let Ok(idx) = usize::try_from(slot)
                                && idx < 36
                            {
                                locked_player_slot = Some(idx);
                            }
                        }
                        4 => {
                            target_entity = Some(r.i32()?);
                            backpack_host_entity = target_entity;
                            let handler = r.string(32767)?;
                            let provider_id = r.string(32767)?;
                            let slot = r.i32()?;
                            backpack_host = Self::backpack_handler_slot(&handler, slot);
                            backpack_provider = Some((handler, provider_id, slot));
                        }
                        5 => {
                            target_entity = Some(r.i32()?);
                            backpack_host_entity = target_entity;
                            let handler = r.string(32767)?;
                            let provider_id = r.string(32767)?;
                            let slot = r.i32()?;
                            backpack_host = Self::backpack_handler_slot(&handler, slot);
                            backpack_provider = Some((handler, provider_id, slot));
                            let sub = r.i32()?;
                            backpack_subslot = Some(
                                usize::try_from(sub)
                                    .ok()
                                    .filter(|slot| *slot < MAX_OWN_SLOTS)
                                    .ok_or_else(|| Error::new("invalid sub-backpack slot"))?,
                            );
                            let _save = r.bool()?;
                        }
                        other => {
                            return Err(Error::new(format!(
                                "unknown BackpackContext type {other}"
                            )));
                        }
                    }
                    if r.bool()? {
                        backpack_uuid = Some(r.uuid()?);
                        let _rev = r.varlong()?;
                        opening_contents = Some(r.nbt()?);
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
                if !(0..=12).contains(&cols_taken) {
                    return Err(Error::new("invalid backpack columns"));
                }
                if backpack_uuid.is_some() {
                    let rows = inv_slots.div_ceil(if inv_slots <= 81 { 9 } else { 12 });
                    inv_slots = inv_slots
                        .checked_sub(cols_taken as usize * rows)
                        .ok_or_else(|| Error::new("backpack columns exceed inventory"))?;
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

        let mut state = Self {
            variant,
            own_slots,
            inv_slots,
            upg_slots,
            target_entity,
            page,
            backpack_page: 0,
            locked_player_slot,
            backpack_pos,
            backpack_host,
            backpack_subslot,
            backpack_host_entity,
            backpack_provider,
            cols_taken,
            cursor_update: None,
            contents_update: None,
            curio_tags: BTreeMap::new(),
            render_flags: BTreeMap::new(),
            active_flags: BTreeMap::new(),
            icons: BTreeMap::new(),
            render_page: 0,
            backpack_contents: BTreeMap::new(),
            backpack_contents_sizes: BTreeMap::new(),
            client_info: None,
            settings_category: "no_sort",
            selected_settings: BTreeMap::new(),
            sort_by: 0,
            selected_upgrade: 0,
            upgrade_enabled: BTreeMap::new(),
            accessory_holder: None,
            accessory_containers: BTreeMap::new(),
            accessory_properties: Self::default_accessory_properties(),
            accessory_dirty_items: BTreeMap::new(),
            accessory_dirty_cosmetics: BTreeMap::new(),
            edit_property: None,
            edit_text: String::new(),
            main_settings: BTreeMap::from([
                ("shiftClickOpenTab".into(), false),
                ("keepTabOpen".into(), true),
                ("keepSearchPhrase".into(), true),
            ]),
            memory_ignore_nbt: true,
            settings_slot: 0,
            settings_colors: BTreeMap::new(),
            display_settings: None,
            upgrade_items: BTreeMap::new(),
            filter_parent: 0,
            backpack_uuid,
            backpack_contents_uuid: None,
            accessory_slot_types: BTreeMap::new(),
            accessory_groups: BTreeMap::new(),
            accessory_entity_slots: BTreeMap::new(),
            accessory_extra_properties: BTreeMap::new(),
            unique_groups: BTreeSet::new(),
            group_page: 0,
            upgrade_recipes: Vec::new(),
            recipe_page: 0,
            command_template: 0,
            command_error: None,
            curio_stacks: BTreeMap::new(),
            curio_stack_tags: BTreeMap::new(),
            curio_registry: None,
        };
        if let Some(contents) = opening_contents {
            state.hydrate_backpack(&contents)?;
        }
        Ok(state)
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
                if self.inv_slots + self.upg_slots > dynamic_total || self.upg_slots == 0 {
                    self.inv_slots = dynamic_total - self.upg_slots;
                }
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
        let visible = self.backpack_visible();
        let fixed = self.fixed_own_slots();
        slots.retain(|&slot| {
            own_slot_index(slot).is_none_or(|own| own < fixed || visible.contains(&own))
        });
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

    fn fixed_own_slots(&self) -> usize {
        match self.variant {
            Variant::AccessoriesExperimental | Variant::Curios => 5.min(self.own_slots),
            Variant::AetherAccessories => 13.min(self.own_slots),
            _ => 0,
        }
    }

    fn page_slots(&self) -> usize {
        match self.variant {
            Variant::AccessoriesOriginal | Variant::AccessoriesExperimental | Variant::Curios => 20,
            Variant::L2TabsCurios => 54,
            Variant::AetherAccessories => 20,
            _ => BACKPACK_PAGE_SLOTS,
        }
    }

    fn backpack_last_page(&self) -> usize {
        self.own_slots
            .saturating_sub(self.fixed_own_slots())
            .saturating_sub(1)
            / self.page_slots()
    }

    fn backpack_visible(&self) -> std::ops::Range<usize> {
        let first = self.fixed_own_slots() + self.backpack_page * self.page_slots();
        first..(first + self.page_slots()).min(self.own_slots)
    }

    pub(super) fn take_cursor_update(&mut self) -> Option<Option<Stack>> {
        self.cursor_update.take()
    }

    pub(super) fn take_contents_update(
        &mut self,
    ) -> Option<(i32, Vec<Option<Stack>>, Option<Stack>)> {
        self.contents_update.take()
    }

    pub(super) fn set_player_entity(&mut self, entity: i32) {
        if self.target_entity.is_none() {
            self.target_entity = Some(entity);
        }
    }

    pub(super) fn wheel(&mut self, point: (f32, f32), delta: f32) -> bool {
        if self.uses_accessories()
            && contains([178.0, 18.0, 60.0, 70.0], point)
            && self.accessory_groups.len() > 4
        {
            self.group_page = if delta > 0.0 {
                self.group_page.saturating_sub(1)
            } else {
                (self.group_page + 1).min(self.accessory_groups.len().saturating_sub(1) / 4)
            };
            return true;
        }
        if contains([178.0, 90.0, 60.0, 80.0], point) && self.render_flags.len() > 5 {
            self.render_page = if delta > 0.0 {
                self.render_page.saturating_sub(1)
            } else {
                (self.render_page + 1).min(self.render_flags.len().saturating_sub(1) / 5)
            };
            return true;
        }
        let slot_area = if self.variant == Variant::AetherAccessories {
            [382.0, 18.0, 72.0, 90.0]
        } else {
            [8.0, 18.0, 162.0, 126.0]
        };
        if self.backpack_last_page() == 0 || !contains(slot_area, point) {
            return false;
        }
        if delta > 0.0 {
            self.backpack_page = self.backpack_page.saturating_sub(1);
        } else if delta < 0.0 {
            self.backpack_page = (self.backpack_page + 1).min(self.backpack_last_page());
        }
        true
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
        if matches!(
            self.variant,
            Variant::AccessoriesExperimental | Variant::Curios
        ) && own < 5
        {
            return if own == 0 {
                Some((77.0, 37.0))
            } else {
                let i = own - 1;
                Some((36.0 + (i % 2) as f32 * 18.0, 18.0 + (i / 2) as f32 * 18.0))
            };
        }
        if matches!(
            self.variant,
            Variant::AccessoriesOriginal
                | Variant::AccessoriesExperimental
                | Variant::Curios
                | Variant::L2TabsCurios
        ) {
            let visible = self.backpack_visible();
            if !visible.contains(&own) {
                return None;
            }
            let i = own - visible.start;
            let (x, columns) = if self.variant == Variant::L2TabsCurios {
                (8.0, 9)
            } else {
                (98.0, 4)
            };
            return Some((
                x + (i % columns) as f32 * 18.0,
                18.0 + (i / columns) as f32 * 18.0,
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
                _ => {
                    let visible = self.backpack_visible();
                    if !visible.contains(&own) {
                        return None;
                    }
                    let index = own - visible.start;
                    Some((
                        382.0 + (index % 4) as f32 * 18.0,
                        18.0 + (index / 4) as f32 * 18.0,
                    ))
                }
            };
        }
        Some((
            8.0 + (own % 9) as f32 * 18.0,
            18.0 + (own / 9) as f32 * 18.0,
        ))
    }

    fn backpack_handler_slot(handler: &str, slot: i32) -> Option<usize> {
        match (handler, slot) {
            ("main", 0..=35) => Some(slot as usize),
            ("offhand", 0) => Some(504),
            ("armor", 0) => Some(502),
            _ => None,
        }
    }

    pub(super) fn backpack_host_slot(&self) -> Option<usize> {
        (self.backpack_subslot.is_none() && self.backpack_host_entity.is_none())
            .then_some(self.backpack_host)
            .flatten()
    }

    pub(super) fn backpack_block_pos(&self) -> Option<[i32; 3]> {
        self.backpack_subslot
            .is_none()
            .then_some(self.backpack_pos)
            .flatten()
    }

    pub(super) fn backpack_host_context(
        &self,
    ) -> Option<(Option<i32>, Option<[i32; 3]>, Option<usize>, Option<usize>)> {
        self.variant.is_backpack().then_some((
            self.backpack_host_entity,
            self.backpack_pos,
            self.backpack_host,
            self.backpack_subslot,
        ))
    }

    pub(super) fn backpack_host_provider(&self) -> Option<(&str, &str, i32)> {
        self.backpack_provider
            .as_ref()
            .map(|(handler, id, slot)| (handler.as_str(), id.as_str(), *slot))
    }

    pub(super) fn backpack_contents(&self, uuid: u128) -> Option<&Tag> {
        self.backpack_contents.get(&uuid)
    }

    pub(super) fn sync_upgrade_items(&mut self, items: Vec<Option<Tag>>) -> Result<()> {
        if items.len() != self.upg_slots {
            return Err(Error::new(
                "upgrade metadata count differs from host layout",
            ));
        }
        let mut parsed = BTreeMap::new();
        let mut enabled = BTreeMap::new();
        for (slot, item) in items.into_iter().enumerate() {
            match item {
                Some(item @ Tag::Compound(_)) => {
                    if !matches!(item.get("id"), Some(Tag::String(_))) {
                        return Err(Error::new("missing upgrade item identifier"));
                    }
                    enabled.insert(
                        slot,
                        !matches!(
                            item.get("components")
                                .and_then(|tag| tag.get("sophisticatedcore:enabled")),
                            Some(Tag::Byte(0))
                        ),
                    );
                    parsed.insert(slot, item);
                }
                Some(_) => return Err(Error::new("invalid upgrade item metadata")),
                None => {}
            }
        }
        let unchanged = self.upgrade_items.len() == parsed.len()
            && self.upgrade_items.iter().all(|(slot, stored)| {
                parsed.get(slot).is_some_and(|item| {
                    stored.get("id") == item.get("id")
                        && stored.get("components") == item.get("components")
                })
            });
        if unchanged {
            return Ok(());
        }
        self.upgrade_items = parsed;
        self.upgrade_enabled = enabled;
        self.upgrade_recipes.clear();
        Ok(())
    }

    pub(super) fn set_backpack_item_layout(
        &mut self,
        item: &str,
        inventory: Option<usize>,
        upgrades: Option<usize>,
        columns: Option<usize>,
    ) -> bool {
        if self.backpack_uuid.is_some() {
            return false;
        }
        let defaults = match item {
            "sophisticatedbackpacks:backpack" => (27, 1),
            "sophisticatedbackpacks:copper_backpack" => (45, 1),
            "sophisticatedbackpacks:iron_backpack" => (54, 2),
            "sophisticatedbackpacks:gold_backpack" => (81, 3),
            "sophisticatedbackpacks:diamond_backpack" => (108, 5),
            "sophisticatedbackpacks:netherite_backpack" => (120, 7),
            _ => return false,
        };
        let base = inventory.unwrap_or(defaults.0);
        let columns = columns.unwrap_or(self.cols_taken.max(0) as usize);
        let rows = base.div_ceil(if base <= 81 { 9 } else { 12 });
        let Some(inventory) = columns
            .checked_mul(rows)
            .and_then(|used| base.checked_sub(used))
        else {
            return false;
        };
        if columns > 12 || !self.set_backpack_layout(inventory, upgrades.unwrap_or(defaults.1)) {
            return false;
        }
        self.cols_taken = columns as i32;
        true
    }

    pub(super) fn set_backpack_contents_uuid(&mut self, uuid: u128) -> Result<()> {
        if self.backpack_uuid.is_some() {
            return Ok(());
        }
        let mut next = self.clone();
        next.backpack_contents_uuid = Some(uuid);
        if let Some(contents) = self.backpack_contents.get(&uuid) {
            next.hydrate_backpack(contents)?;
        }
        *self = next;
        Ok(())
    }

    pub(super) fn set_backpack_preferences(
        &mut self,
        open_tab: Option<i32>,
        sort_by: Option<usize>,
    ) {
        if let Some(tab) = open_tab.and_then(|tab| usize::try_from(tab).ok())
            && tab < self.upg_slots
        {
            self.selected_upgrade = tab;
        }
        if let Some(sort) = sort_by.filter(|sort| *sort < 4) {
            self.sort_by = sort;
        }
    }

    pub(super) fn set_backpack_layout(&mut self, inventory: usize, upgrades: usize) -> bool {
        if !self.variant.is_backpack()
            || inventory
                .checked_add(upgrades)
                .is_none_or(|count| count > MAX_OWN_SLOTS)
        {
            return false;
        }
        self.inv_slots = inventory;
        self.upg_slots = upgrades;
        self.upgrade_items.retain(|slot, _| *slot < upgrades);
        self.upgrade_enabled.retain(|slot, _| *slot < upgrades);
        self.selected_upgrade = self.selected_upgrade.min(upgrades.saturating_sub(1));
        self.own_slots = if self.variant == Variant::SophisticatedSettings {
            inventory
        } else {
            self.own_slots.max(inventory + upgrades)
        };
        self.backpack_page = self.backpack_page.min(self.backpack_last_page());
        true
    }

    pub(super) fn upgrade_slot_range(&self) -> std::ops::Range<usize> {
        self.inv_slots..self.inv_slots + self.upg_slots
    }

    #[cfg(test)]
    pub(super) fn sync_upgrade_names(&mut self, names: Vec<Option<String>>) {
        if names.len() != self.upg_slots {
            return;
        }
        self.upgrade_items
            .retain(|slot, _| names.get(*slot).is_some_and(Option::is_some));
        for (slot, name) in names.into_iter().enumerate() {
            if let Some(name) = name {
                let changed = self
                    .upgrade_items
                    .get(&slot)
                    .and_then(|item| item.get("id"))
                    .is_none_or(
                        |id| !matches!(id, Tag::String(id) if id.to_string_lossy() == name),
                    );
                if changed {
                    self.upgrade_items.insert(
                        slot,
                        Tag::compound([("id", Tag::String(name.as_str().into()))]),
                    );
                    self.upgrade_enabled.remove(&slot);
                    if slot == self.selected_upgrade {
                        self.upgrade_recipes.clear();
                    }
                }
            }
        }
    }

    pub(super) fn upgrade_child_spans(&self) -> Vec<(usize, std::ops::Range<usize>)> {
        if self.variant != Variant::SophisticatedBackpack {
            return Vec::new();
        }
        let mut first = self.inv_slots + self.upg_slots;
        let mut spans = Vec::new();
        // UpgradeHandler iterates installed slots in ascending order; menu appends each container's children.
        for (&slot, item) in &self.upgrade_items {
            let Some(Tag::String(id)) = item.get("id") else {
                return Vec::new();
            };
            let count = match id.to_string_lossy().as_str() {
                "sophisticatedbackpacks:stonecutter_upgrade" => 2,
                "sophisticatedbackpacks:tank_upgrade" => 4,
                "sophisticatedbackpacks:battery_upgrade" => 2,
                "sophisticatedbackpacks:anvil_upgrade" => 3,
                "sophisticatedbackpacks:smithing_upgrade" => 4,
                "sophisticatedbackpacks:smelting_upgrade"
                | "sophisticatedbackpacks:smoking_upgrade"
                | "sophisticatedbackpacks:blasting_upgrade" => 3,
                "sophisticatedbackpacks:pump_upgrade"
                | "sophisticatedbackpacks:advanced_pump_upgrade"
                | "sophisticatedbackpacks:xp_pump_upgrade"
                | "sophisticatedbackpacks:inception_upgrade" => 0,
                // Filter/disc counts are server-configurable. Never infer their span from an item name.
                _ => return Vec::new(),
            };
            let end = first + count;
            if end > self.own_slots {
                return Vec::new();
            }
            spans.push((slot, first..end));
            first = end;
        }
        if first != self.own_slots {
            return Vec::new();
        }
        spans
    }

    pub(super) fn upgrade_recipe_sources(&self) -> Vec<(usize, usize, &'static str)> {
        self.upgrade_child_spans().into_iter().filter_map(|(slot, span)| {
            let item = self.upgrade_items.get(&slot)?;
            matches!(item.get("id"), Some(Tag::String(id)) if id.to_string_lossy() == "sophisticatedbackpacks:stonecutter_upgrade")
                .then_some((slot, own_slot_id(span.start), "minecraft:stonecutting"))
        }).collect()
    }

    pub(super) fn upgrade_recipe_source(&self) -> Option<(usize, &'static str)> {
        self.upgrade_recipe_sources()
            .into_iter()
            .find_map(|(upgrade, input, recipe_type)| {
                (upgrade == self.selected_upgrade).then_some((input, recipe_type))
            })
    }

    pub(super) fn set_upgrade_recipes_for(
        &mut self,
        upgrade: usize,
        recipes: Vec<(i32, String, Stack)>,
    ) {
        if upgrade == self.selected_upgrade && self.upgrade_recipe_source().is_some() {
            self.set_upgrade_recipes(recipes);
        }
    }

    pub(super) fn set_upgrade_recipes(&mut self, recipes: Vec<(i32, String, Stack)>) {
        if recipes.len() > MAX_OWN_SLOTS || recipes.iter().any(|(index, _, _)| *index < 0) {
            return;
        }
        self.upgrade_recipes = recipes;
        self.recipe_page = self
            .recipe_page
            .min(self.upgrade_recipes.len().saturating_sub(1) / 6);
    }

    fn hydrate_backpack(&mut self, contents: &Tag) -> Result<()> {
        if let Some(settings) = contents.get("settings") {
            self.selected_settings.remove("no_sort");
            self.selected_settings.remove("memory");
            if let Some(Tag::IntArray(slots)) = settings
                .get("no_sort")
                .and_then(|tag| tag.get("selectedSlots"))
            {
                if slots.len() > MAX_OWN_SLOTS
                    || slots
                        .iter()
                        .any(|slot| *slot < 0 || *slot as usize >= MAX_OWN_SLOTS)
                {
                    return Err(Error::new("invalid backpack no-sort slots"));
                }
                self.selected_settings
                    .insert("no_sort", slots.iter().map(|slot| *slot as usize).collect());
            }
            if let Some(memory) = settings.get("memory") {
                let mut selected = BTreeSet::new();
                for key in ["slotFilterItems", "slotFilterStacks"] {
                    if let Some(Tag::Compound(filters)) = memory.get(key) {
                        for key in filters.keys() {
                            let slot = key
                                .to_string_lossy()
                                .parse::<usize>()
                                .map_err(|_| Error::new("invalid backpack memory slot"))?;
                            if slot >= MAX_OWN_SLOTS {
                                return Err(Error::new("backpack memory slot exceeds limit"));
                            }
                            selected.insert(slot);
                        }
                    }
                }
                self.selected_settings.insert("memory", selected);
                self.memory_ignore_nbt = !matches!(memory.get("ignoreNbt"), Some(Tag::Byte(0)));
            }
            for category in ["no_sort", "item_display"] {
                if let Some(Tag::Int(color)) =
                    settings.get(category).and_then(|tag| tag.get("color"))
                {
                    self.settings_colors.insert(category, *color);
                }
            }
            self.display_settings = settings.get("item_display").cloned();
            if let Some(Tag::IntArray(slots)) = self
                .display_settings
                .as_ref()
                .and_then(|tag| tag.get("slots"))
            {
                if slots
                    .iter()
                    .any(|slot| *slot < 0 || *slot as usize >= MAX_OWN_SLOTS)
                    || slots.len() > MAX_OWN_SLOTS
                {
                    return Err(Error::new("invalid displayed backpack slots"));
                }
                self.selected_settings.insert(
                    "item_display",
                    slots.iter().map(|slot| *slot as usize).collect(),
                );
            } else {
                self.selected_settings.remove("item_display");
            }
            if let Some(global) = settings
                .get("backpackGlobal")
                .or_else(|| settings.get("global"))
            {
                for (name, default) in [
                    ("shiftClickOpenTab", false),
                    ("keepTabOpen", true),
                    ("keepSearchPhrase", true),
                ] {
                    self.main_settings.insert(
                        name.into(),
                        match global.get(name) {
                            Some(Tag::Byte(value)) => *value != 0,
                            _ => default,
                        },
                    );
                }
            }
        }
        if let Some(inventory) = contents.get("inventory") {
            if let Some(Tag::Int(size)) = inventory.get("Size") {
                let size = usize::try_from(*size)
                    .map_err(|_| Error::new("negative backpack inventory size"))?;
                if size > MAX_OWN_SLOTS {
                    return Err(Error::new("backpack inventory too large"));
                }
                self.inv_slots = size;
            }
        }
        if let Some(upgrades) = contents.get("upgradeInventory") {
            if let Some(Tag::Int(size)) = upgrades.get("Size") {
                let size = usize::try_from(*size)
                    .map_err(|_| Error::new("negative backpack upgrade size"))?;
                if self
                    .inv_slots
                    .checked_add(size)
                    .is_none_or(|total| total > MAX_OWN_SLOTS)
                {
                    return Err(Error::new("too many backpack slots"));
                }
                self.upg_slots = size;
            }
            if let Some(Tag::List(items)) = upgrades.get("Items") {
                if items.len() > MAX_OWN_SLOTS {
                    return Err(Error::new("too many backpack upgrades"));
                }
                let mut upgrade_items = BTreeMap::new();
                let mut enabled = BTreeMap::new();
                for item in items {
                    let slot = match item.get("Slot") {
                        Some(Tag::Int(slot)) => *slot,
                        Some(Tag::Byte(slot)) => i32::from(*slot as u8),
                        _ => return Err(Error::new("missing backpack upgrade slot")),
                    };
                    let slot =
                        usize::try_from(slot).map_err(|_| Error::new("negative upgrade slot"))?;
                    if slot >= self.upg_slots {
                        return Err(Error::new("backpack upgrade slot exceeds size"));
                    }
                    let components = item.get("components");
                    enabled.insert(
                        slot,
                        !matches!(
                            components.and_then(|tag| tag.get("sophisticatedcore:enabled")),
                            Some(Tag::Byte(0))
                        ),
                    );
                    upgrade_items.insert(slot, item.clone());
                }
                self.upgrade_items = upgrade_items;
                self.upgrade_enabled = enabled;
            }
        }
        self.own_slots = if self.variant == Variant::SophisticatedSettings {
            self.inv_slots
        } else {
            self.own_slots
                .max(self.inv_slots + self.upg_slots)
                .min(MAX_OWN_SLOTS)
        };
        self.selected_upgrade = self.selected_upgrade.min(self.upg_slots.saturating_sub(1));
        Ok(())
    }

    fn upgrade_filters(&self) -> Vec<(String, Tag)> {
        let mut filters = Vec::new();
        if let Some(Tag::Compound(components)) = self
            .upgrade_items
            .get(&self.selected_upgrade)
            .and_then(|item| item.get("components"))
        {
            for (name, tag) in components {
                let name = name.to_string_lossy();
                if [
                    "sophisticatedcore:filter_attributes",
                    "sophisticatedcore:input_filter_attributes",
                    "sophisticatedcore:fuel_filter_attributes",
                    "sophisticatedcore:alchemy_filter_attributes",
                ]
                .contains(&name.as_str())
                {
                    filters.push((name, tag.clone()));
                }
            }
        }
        filters
    }

    fn upgrade_command_templates(&self) -> Vec<&'static str> {
        let id = self
            .upgrade_items
            .get(&self.selected_upgrade)
            .and_then(|item| item.get("id"));
        let name = match id {
            Some(Tag::String(id)) => id.to_string_lossy(),
            _ => String::new(),
        };
        let mut commands = vec!["{}"];
        if name.contains("jukebox") {
            commands.extend([
                "{action:play}",
                "{action:stop}",
                "{action:next}",
                "{action:previous}",
                "{shuffle:1b}",
                "{repeat:all}",
            ]);
        } else if name.contains("xp_pump") {
            commands.extend([
                "{level:0}",
                "{levelsToStore:1}",
                "{levelsToTake:1}",
                "{mendItems:1b}",
                "{action:take}",
                "{action:store}",
                "{action:takeAll}",
                "{action:storeAll}",
                "{direction:input}",
            ]);
        } else if name.contains("pump") {
            commands.extend([
                "{isInput:1b}",
                "{interactWithHand:1b}",
                "{interactWithWorld:1b}",
                "{interactWithFluidHandlers:1b}",
                "{setFluid:{index:0,fluid:{}}}",
            ]);
        } else if name.contains("alchemy") {
            commands.extend([
                "{matchAll:1b}",
                "{matchDuration:1b}",
                "{matchAmplifier:1b}",
                "{slot:0,condition:always,value:-1.0f}",
                "{entityMatch:players}",
            ]);
        } else if name.contains("compacting") {
            commands.extend(["{shouldWorkdInGUI:1b}", "{shouldCompactNonUncraftable:1b}"]);
        } else if name.contains("void") {
            commands.extend(["{shouldWorkdInGUI:1b}", "{setFluid:{index:0,fluid:{}}}"]);
        } else if name.contains("magnet") {
            commands.extend(["{pickupItems:1b}", "{pickupXp:1b}"]);
        } else if name.contains("feeding") {
            commands.push("{feedImmediatelyWhenHurt:1b}");
        } else if name.contains("tool_swapper") {
            commands.push("{shouldSwapWeapon:1b}");
        } else if name.contains("anvil") {
            commands.extend([r#"{itemName:""}"#, "{shiftClickIntoStorage:1b}"]);
        } else if name.contains("crafting") {
            commands.extend(["{shiftClickIntoStorage:1b}", "{refill_crafting_grid:1b}"]);
        } else if name.contains("stonecutter") {
            commands.extend(["{shiftClickIntoStorage:1b}", "{refill_input:1b}"]);
        } else if name.contains("smithing") {
            commands.push("{shiftClickIntoStorage:1b}");
        }
        commands
    }

    fn backpack_extra_controls(&self) -> Vec<(String, String, [f32; 4])> {
        let mut controls = Vec::new();
        if self.variant == Variant::SophisticatedSettings {
            for (index, (id, label)) in [
                (
                    "main-shiftClickOpenTab",
                    format!("Tab first: {}", self.main_settings["shiftClickOpenTab"]),
                ),
                (
                    "main-keepTabOpen",
                    format!("Keep tab: {}", self.main_settings["keepTabOpen"]),
                ),
                (
                    "main-keepSearchPhrase",
                    format!("Keep search: {}", self.main_settings["keepSearchPhrase"]),
                ),
                (
                    "ignore-nbt",
                    format!("Ignore NBT: {}", self.memory_ignore_nbt),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                controls.push((
                    id.into(),
                    label,
                    [178.0, 18.0 + index as f32 * 18.0, 140.0, 15.0],
                ));
            }
            if self.settings_category == "item_display" {
                for (index, (id, label)) in [
                    ("display-cw", "Rotate clockwise"),
                    ("display-ccw", "Rotate anticlockwise"),
                    ("display-forward", "Move forward"),
                    ("display-back", "Move back"),
                    ("display-reset", "Reset offset"),
                    ("display-side", "Display side"),
                ]
                .into_iter()
                .enumerate()
                {
                    controls.push((
                        id.into(),
                        label.into(),
                        [322.0, 148.0 + index as f32 * 18.0, 60.0, 15.0],
                    ));
                }
            }
            if self.settings_category != "memory" {
                controls.push((
                    "settings-color".into(),
                    format!(
                        "Color: {}",
                        self.settings_colors
                            .get(self.settings_category)
                            .copied()
                            .unwrap_or(14)
                    ),
                    [322.0, 126.0, 60.0, 15.0],
                ));
            }
        } else if self.variant == Variant::SophisticatedBackpack {
            if self.upgrade_items.contains_key(&self.selected_upgrade) {
                controls.push((
                    "upgrade-command".into(),
                    "Edit upgrade command (NBT)".into(),
                    [178.0, 162.0, 204.0, 15.0],
                ));
                controls.push((
                    "command-prev".into(),
                    "Prev command".into(),
                    [246.0, 180.0, 66.0, 15.0],
                ));
                controls.push((
                    "command-next".into(),
                    "Next command".into(),
                    [316.0, 180.0, 66.0, 15.0],
                ));
            }
            if !self.upgrade_recipes.is_empty() && self.upgrade_recipe_source().is_some() {
                for (index, (_, label, _)) in self
                    .upgrade_recipes
                    .iter()
                    .enumerate()
                    .skip(self.recipe_page * 6)
                    .take(6)
                {
                    controls.push((
                        format!("recipe-{index}"),
                        label.clone(),
                        [
                            178.0,
                            18.0 + (index - self.recipe_page * 6) as f32 * 18.0,
                            140.0,
                            16.0,
                        ],
                    ));
                }
                controls.push((
                    "recipe-prev".into(),
                    "Previous recipes".into(),
                    [178.0, 128.0, 140.0, 15.0],
                ));
                controls.push((
                    "recipe-next".into(),
                    "Next recipes".into(),
                    [178.0, 146.0, 140.0, 15.0],
                ));
            }
            let filters = self.upgrade_filters();
            if let Some((parent, attributes)) =
                filters.get(self.filter_parent.min(filters.len().saturating_sub(1)))
            {
                controls.push((
                    "filter-parent".into(),
                    parent.rsplit(':').next().unwrap_or(parent).into(),
                    [178.0, 18.0, 140.0, 15.0],
                ));
                for (index, (field, label)) in [
                    ("is_allow_list", "Allow list"),
                    ("match_durability", "Durability"),
                    ("match_components", "Components"),
                    ("match_any_tag", "Any tag"),
                ]
                .into_iter()
                .enumerate()
                {
                    let enabled =
                        matches!(attributes.get(field),Some(Tag::Byte(value)) if *value!=0);
                    controls.push((
                        format!("filter-{field}"),
                        format!("{label}: {enabled}"),
                        [178.0, 36.0 + index as f32 * 18.0, 140.0, 15.0],
                    ));
                }
                let primary = attributes
                    .get("primary_match")
                    .and_then(|tag| {
                        if let Tag::String(name) = tag {
                            Some(name.to_string_lossy())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| "item".into());
                controls.push((
                    "filter-primary".into(),
                    format!("Match: {primary}"),
                    [178.0, 146.0, 140.0, 15.0],
                ));
                controls.push((
                    "filter-add-tag".into(),
                    "Add filter tag".into(),
                    [178.0, 110.0, 140.0, 15.0],
                ));
                controls.push((
                    "filter-remove-tag".into(),
                    "Remove filter tag".into(),
                    [178.0, 128.0, 140.0, 15.0],
                ));
            }
        }
        controls
    }

    fn backpack_extra_click(&mut self, point: (f32, f32)) -> Option<Action> {
        let (id, _, _) = self
            .backpack_extra_controls()
            .into_iter()
            .find(|(_, _, rect)| contains(*rect, point))?;
        if id == "upgrade-command" || id == "command-prev" || id == "command-next" {
            let templates = self.upgrade_command_templates();
            if id == "command-prev" {
                self.command_template = self.command_template.saturating_sub(1);
            } else if id == "command-next" {
                self.command_template = (self.command_template + 1) % templates.len();
            }
            self.edit_property = Some("upgrade-command".into());
            self.edit_text = templates[self.command_template.min(templates.len() - 1)].into();
            self.command_error = None;
            return Some(Action::Consumed);
        }
        if id == "recipe-prev" {
            self.recipe_page = self.recipe_page.saturating_sub(1);
            return Some(Action::Consumed);
        }
        if id == "recipe-next" {
            self.recipe_page =
                (self.recipe_page + 1).min(self.upgrade_recipes.len().saturating_sub(1) / 6);
            return Some(Action::Consumed);
        }
        if let Some(index) = id
            .strip_prefix("recipe-")
            .and_then(|index| index.parse::<usize>().ok())
        {
            let ordinal = self.upgrade_recipes.get(index)?.0;
            return Some(Self::backpack_packet(Tag::compound([
                ("containerId", Tag::Int(self.selected_upgrade as i32)),
                ("selectedRecipeIndex", Tag::Int(ordinal)),
            ])));
        }
        if id == "settings-color" {
            let color = (self
                .settings_colors
                .get(self.settings_category)
                .copied()
                .unwrap_or(14)
                + 1)
            .rem_euclid(16);
            self.settings_colors.insert(self.settings_category, color);
            return Some(self.settings_packet("color", Tag::Int(color)));
        }
        if id.starts_with("display-") {
            let slot = Tag::Int(self.settings_slot as i32);
            let action = match id.as_str() {
                "display-cw" => self.settings_packet("rotateClockwise", slot),
                "display-ccw" => self.settings_packet("rotateCounterClockwise", slot),
                "display-reset" => self.settings_packet("resetZOffset", slot),
                "display-forward" | "display-back" => Self::backpack_packet(Tag::compound([
                    ("categoryName", Tag::String("item_display".into())),
                    ("changeZOffset", Tag::Byte(1)),
                    ("slot", slot),
                    (
                        "offsetChange",
                        Tag::Int(if id == "display-forward" { 1 } else { -1 }),
                    ),
                ])),
                "display-side" => {
                    self.edit_property = Some("displaySide".into());
                    self.edit_text = self
                        .display_settings
                        .as_ref()
                        .and_then(|tag| tag.get("displaySide"))
                        .and_then(|tag| {
                            if let Tag::String(side) = tag {
                                Some(side.to_string_lossy())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| "front".into());
                    Action::Consumed
                }
                _ => Action::Consumed,
            };
            return Some(action);
        }
        if let Some(name) = id.strip_prefix("main-") {
            let enabled = self.main_settings.get_mut(name)?;
            *enabled = !*enabled;
            let context = Self::backpack_packet(Tag::compound([
                ("categoryName", Tag::String("backpackGlobal".into())),
                ("context", Tag::Int(1)),
            ]));
            let update = Self::backpack_packet(Tag::compound([
                ("categoryName", Tag::String("backpackGlobal".into())),
                (name, Tag::Byte(i8::from(*enabled))),
            ]));
            if let (Action::Send(channel, context), Action::Send(_, update)) = (context, update) {
                return Some(Action::SendMany(vec![
                    (channel, context),
                    (channel, update),
                ]));
            }
            return Some(Action::Consumed);
        }
        if id == "ignore-nbt" {
            self.memory_ignore_nbt = !self.memory_ignore_nbt;
            return Some(Self::backpack_packet(Tag::compound([
                ("categoryName", Tag::String("memory".into())),
                ("ignoreNbt", Tag::Byte(i8::from(self.memory_ignore_nbt))),
            ])));
        }
        let filters = self.upgrade_filters();
        if id == "filter-parent" {
            self.filter_parent = (self.filter_parent + 1) % filters.len();
            return Some(Action::Consumed);
        }
        let (parent, attributes) =
            filters.get(self.filter_parent.min(filters.len().saturating_sub(1)))?;
        if id == "filter-add-tag" || id == "filter-remove-tag" {
            self.edit_property = Some(format!(
                "{}:{parent}",
                if id == "filter-add-tag" {
                    "addTagName"
                } else {
                    "removeTagName"
                }
            ));
            self.edit_text.clear();
            return Some(Action::Consumed);
        }
        if id == "filter-primary" {
            let current = attributes
                .get("primary_match")
                .and_then(|tag| {
                    if let Tag::String(name) = tag {
                        Some(name.to_string_lossy())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "item".into());
            let next = match current.as_str() {
                "item" => "mod",
                "mod" => "tags",
                _ => "item",
            };
            if let Some(Tag::Compound(fields)) = self
                .upgrade_items
                .get_mut(&self.selected_upgrade)
                .and_then(|item| item.get_mut("components"))
                .and_then(|tag| tag.get_mut(parent))
            {
                fields.insert("primary_match".into(), Tag::String(next.into()));
            }
            return Some(Self::backpack_packet(Tag::compound([
                ("containerId", Tag::Int(self.selected_upgrade as i32)),
                ("parentTagKey", Tag::String(parent.as_str().into())),
                ("primaryMatch", Tag::String(next.into())),
            ])));
        }
        let (command, field) = match id.as_str() {
            "filter-is_allow_list" => ("isAllowList", "is_allow_list"),
            "filter-match_durability" => ("matchDurability", "match_durability"),
            "filter-match_components" => ("matchNbt", "match_components"),
            "filter-match_any_tag" => ("matchAnyTag", "match_any_tag"),
            _ => return Some(Action::Consumed),
        };
        let value = Tag::Byte(i8::from(
            !matches!(attributes.get(field),Some(Tag::Byte(value)) if *value!=0),
        ));
        if let Some(Tag::Compound(fields)) = self
            .upgrade_items
            .get_mut(&self.selected_upgrade)
            .and_then(|item| item.get_mut("components"))
            .and_then(|tag| tag.get_mut(parent))
        {
            fields.insert(field.into(), value.clone());
        }
        Some(Self::backpack_packet(Tag::compound([
            ("containerId", Tag::Int(self.selected_upgrade as i32)),
            ("parentTagKey", Tag::String(parent.as_str().into())),
            (command, value),
        ])))
    }

    fn default_accessory_properties() -> BTreeMap<String, Tag> {
        let mut properties = BTreeMap::new();
        for (name, value) in [
            ("equip_control", 0),
            ("column_amount", 1),
            ("widget_type", 2),
        ] {
            properties.insert(name.into(), Tag::Int(value));
        }
        for name in [
            "main_widget_position",
            "side_widget_position",
            "unused_slots",
            "cosmetic",
            "group_filter",
            "group_filter_open",
            "crafting_grid",
        ] {
            properties.insert(
                name.into(),
                Tag::Byte(i8::from(name == "main_widget_position")),
            );
        }
        properties.insert("filtered_groups".into(), Tag::List(Vec::new()));
        properties
    }

    fn uses_accessories(&self) -> bool {
        matches!(
            self.variant,
            Variant::AccessoriesOriginal
                | Variant::AccessoriesExperimental
                | Variant::AetherAccessories
        )
    }

    pub(super) fn inherit_sync(&mut self, previous: &Self) {
        if self.variant.is_backpack() && previous.variant.is_backpack() {
            self.backpack_contents = previous.backpack_contents.clone();
            self.backpack_contents_sizes = previous.backpack_contents_sizes.clone();
        }
        if matches!(self.variant, Variant::Curios | Variant::AetherAccessories) {
            self.curio_registry = previous.curio_registry.clone();
            if self.target_entity == previous.target_entity {
                self.curio_tags = previous.curio_tags.clone();
                self.curio_stacks = previous.curio_stacks.clone();
                self.curio_stack_tags = previous.curio_stack_tags.clone();
            }
        }
        if !self.uses_accessories() {
            return;
        }
        self.accessory_slot_types = previous.accessory_slot_types.clone();
        self.accessory_groups = previous.accessory_groups.clone();
        self.accessory_entity_slots = previous.accessory_entity_slots.clone();
        self.accessory_extra_properties = previous.accessory_extra_properties.clone();
        self.unique_groups = previous.unique_groups.clone();
        if self.target_entity != previous.target_entity {
            return;
        }
        self.accessory_holder = previous.accessory_holder.clone();
        self.accessory_containers = previous.accessory_containers.clone();
        self.accessory_properties = previous.accessory_properties.clone();
        self.accessory_dirty_items = previous.accessory_dirty_items.clone();
        self.accessory_dirty_cosmetics = previous.accessory_dirty_cosmetics.clone();
        self.render_flags = previous.render_flags.clone();
    }

    fn read_accessory_nbt(reader: &mut Reader<'_>) -> Result<Tag> {
        let bytes = reader.byte_array(4 * 1024 * 1024)?;
        let mut nested = Reader::new(&bytes);
        let tag = nested.nbt()?;
        if nested.remaining() != 0 || !matches!(&tag, Tag::Compound(_)) {
            return Err(Error::new("invalid Accessories NBT carrier"));
        }
        Ok(tag)
    }

    fn accessory_property(reader: &mut Reader<'_>, name: &str) -> Result<Tag> {
        Ok(match name {
            "equip_control" | "column_amount" | "widget_type" => Tag::Int(reader.varint()?),
            "filtered_groups" => {
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut groups = Vec::with_capacity(count);
                for _ in 0..count {
                    groups.push(Tag::String(reader.string(32767)?.as_str().into()));
                }
                Tag::List(groups)
            }
            "main_widget_position"
            | "side_widget_position"
            | "unused_slots"
            | "cosmetic"
            | "group_filter"
            | "group_filter_open"
            | "crafting_grid" => Tag::Byte(i8::from(reader.bool()?)),
            _ => return Err(Error::new("unknown Accessories holder property")),
        })
    }

    fn accessory_payload(&mut self, reader: &mut Reader<'_>) -> Result<bool> {
        let discriminator = reader.varint()?;
        match discriminator {
            0 => {
                let entity = reader.varint()?;
                let tag = Self::read_accessory_nbt(reader)?;
                if reader.remaining() != 0 {
                    return Err(Error::new("trailing Accessories holder snapshot"));
                }
                if self.target_entity != Some(entity) {
                    return Ok(false);
                }
                let mut next = self.clone();
                next.accessory_holder = Some(tag.clone());
                next.accessory_properties = Self::default_accessory_properties();
                next.accessory_containers.clear();
                next.accessory_dirty_items.clear();
                next.accessory_dirty_cosmetics.clear();
                next.render_flags.clear();
                if let Some(Tag::Compound(containers)) = tag.get("accessories_containers") {
                    if containers.len() > MAX_OWN_SLOTS {
                        return Err(Error::new("too many accessory containers"));
                    }
                    for (name, tag) in containers {
                        next.accessory_containers
                            .insert(name.to_string_lossy(), tag.clone());
                    }
                }
                for (property, key) in [
                    ("column_amount", "column_amount"),
                    ("widget_type", "widget_type"),
                    ("main_widget_position", "main_widget_position"),
                    ("side_widget_position", "side_widget_position"),
                    ("unused_slots", "show_unused_slots"),
                    ("cosmetic", "show_cosmetics"),
                    ("group_filter", "show_group_filter"),
                    ("group_filter_open", "is_group_filter_open"),
                    ("filtered_groups", "filtered_groups"),
                    ("crafting_grid", "cosmetics_shown"),
                ] {
                    if let Some(value) = tag.get(key) {
                        next.accessory_properties
                            .insert(property.into(), value.clone());
                    }
                }
                if let Some(Tag::String(control)) = tag.get("equip_control") {
                    if let Some(index) = ["MUST_CROUCH", "MUST_NOT_CROUCH", "DISABLED"]
                        .iter()
                        .position(|name| *name == control.to_string_lossy())
                    {
                        next.accessory_properties
                            .insert("equip_control".into(), Tag::Int(index as i32));
                    }
                }
                next.refresh_accessory_renders()?;
                *self = next;
                Ok(true)
            }
            1 => {
                let entity = reader.varint()?;
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut containers = BTreeMap::new();
                for _ in 0..count {
                    containers.insert(reader.string(32767)?, Self::read_accessory_nbt(reader)?);
                }
                let mut read_dirty = || -> Result<BTreeMap<String, Vec<u8>>> {
                    let count = reader.count(MAX_OWN_SLOTS)?;
                    let mut dirty = BTreeMap::new();
                    for _ in 0..count {
                        dirty.insert(reader.string(32767)?, reader.byte_array(4 * 1024 * 1024)?);
                    }
                    Ok(dirty)
                };
                let dirty = read_dirty()?;
                let cosmetics = read_dirty()?;
                if reader.remaining() != 0 {
                    return Err(Error::new("trailing Accessories container delta"));
                }
                if self.target_entity != Some(entity) {
                    return Ok(false);
                }
                let mut next = self.clone();
                for (name, update) in containers {
                    if let (Some(Tag::Compound(previous)), Tag::Compound(fields)) =
                        (next.accessory_containers.get_mut(&name), &update)
                    {
                        previous.extend(fields.clone());
                    } else {
                        next.accessory_containers.insert(name, update);
                    }
                }
                next.apply_accessory_dirty_items(&dirty, &cosmetics)?;
                next.accessory_dirty_items.extend(dirty);
                next.accessory_dirty_cosmetics.extend(cosmetics);
                if next.accessory_containers.len() > MAX_OWN_SLOTS
                    || next.accessory_dirty_items.len() > MAX_OWN_SLOTS
                    || next.accessory_dirty_cosmetics.len() > MAX_OWN_SLOTS
                    || next
                        .accessory_dirty_items
                        .values()
                        .chain(next.accessory_dirty_cosmetics.values())
                        .map(Vec::len)
                        .sum::<usize>()
                        > 16 * 1024 * 1024
                {
                    return Err(Error::new("Accessories delta cache exceeds bounds"));
                }
                next.refresh_accessory_renders()?;
                *self = next;
                Ok(true)
            }
            2 => {
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut slot_types = BTreeMap::new();
                for _ in 0..count {
                    let name = reader.string(32767)?;
                    let translation = if reader.bool()? {
                        Some(reader.string(32767)?)
                    } else {
                        None
                    };
                    let icon = reader.string(32767)?;
                    let order = reader.i32()?;
                    let amount = reader.i32()?;
                    if amount < 0 || amount as usize > MAX_OWN_SLOTS {
                        return Err(Error::new("invalid Accessories slot amount"));
                    }
                    let count = reader.count(MAX_OWN_SLOTS)?;
                    let mut validators = Vec::with_capacity(count);
                    for _ in 0..count {
                        validators.push(reader.string(32767)?);
                    }
                    let drop_rule = reader.string(32767)?;
                    slot_types.insert(name.clone(),json!({"name":name,"translation":translation,"icon":icon,"order":order,"amount":amount,"validators":validators,"drop_rule":drop_rule}));
                }
                let read_names = |reader: &mut Reader<'_>| -> Result<Vec<String>> {
                    let count = reader.count(MAX_OWN_SLOTS)?;
                    let mut names = Vec::with_capacity(count);
                    for _ in 0..count {
                        names.push(reader.string(32767)?);
                    }
                    Ok(names)
                };
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut entity_slots = BTreeMap::new();
                for _ in 0..count {
                    entity_slots.insert(reader.string(32767)?, read_names(reader)?);
                }
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut groups = BTreeMap::new();
                for _ in 0..count {
                    let name = reader.string(32767)?;
                    let order = reader.i32()?;
                    let slots = read_names(reader)?;
                    let icon = reader.string(32767)?;
                    groups.insert(name, (order, slots, icon));
                }
                let unique_groups = read_names(reader)?.into_iter().collect();
                let count = reader.count(MAX_OWN_SLOTS)?;
                let mut extra = BTreeMap::new();
                for _ in 0..count {
                    extra.insert(
                        reader.string(32767)?,
                        [
                            reader.bool()?,
                            reader.bool()?,
                            reader.bool()?,
                            reader.bool()?,
                        ],
                    );
                }
                if reader.remaining() != 0 {
                    return Err(Error::new("trailing Accessories registry descriptors"));
                }
                self.accessory_slot_types = slot_types;
                self.accessory_entity_slots = entity_slots;
                self.accessory_groups = groups;
                self.unique_groups = unique_groups;
                self.accessory_extra_properties = extra;
                self.group_page = self
                    .group_page
                    .min(self.accessory_groups.len().saturating_sub(1) / 4);
                Ok(true)
            }
            5 => {
                let index = reader.varint()?;
                let _smooth = reader.bool()?;
                if reader.remaining() != 0 || index < 0 || index as usize > MAX_OWN_SLOTS {
                    return Err(Error::new("invalid Accessories scroll"));
                }
                self.page = index;
                Ok(true)
            }
            6 => {
                let property = reader.string(32767)?;
                let value = Self::accessory_property(reader, &property)?;
                if reader.remaining() != 0 {
                    return Err(Error::new("trailing Accessories holder property"));
                }
                self.accessory_properties.insert(property, value);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn apply_accessory_dirty_items(
        &mut self,
        dirty: &BTreeMap<String, Vec<u8>>,
        cosmetics: &BTreeMap<String, Vec<u8>>,
    ) -> Result<()> {
        for (cosmetic, entries) in [(false, dirty), (true, cosmetics)] {
            for (key, bytes) in entries {
                let Some((name, index)) = key.rsplit_once('/') else {
                    return Err(Error::new("invalid Accessories dirty slot key"));
                };
                let index = index
                    .parse::<usize>()
                    .ok()
                    .filter(|index| *index < MAX_OWN_SLOTS)
                    .ok_or_else(|| Error::new("invalid Accessories dirty slot index"))?;
                let mut reader = Reader::new(bytes);
                let item = reader.nbt()?;
                if reader.remaining() != 0 || !matches!(item, Tag::Compound(_)) {
                    return Err(Error::new("invalid Accessories dirty item NBT"));
                }
                let Some(Tag::Compound(container)) = self.accessory_containers.get_mut(name) else {
                    continue;
                };
                let field = if cosmetic { "cosmetics" } else { "items" };
                if matches!(container.get(&JavaString::from("current_size")), Some(Tag::Int(size)) if *size < 0 || index >= *size as usize)
                {
                    continue;
                }
                let list = container
                    .entry(field.into())
                    .or_insert_with(|| Tag::List(Vec::new()));
                let Tag::List(items) = list else {
                    return Err(Error::new("invalid Accessories item list"));
                };
                // ExpandedSimpleContainer.createTag uses an explicit Slot integer on each nonempty item.
                items.retain(|entry| !matches!(entry.get("Slot"), Some(Tag::Int(slot)) if *slot == index as i32));
                let Tag::Compound(mut fields) = item else {
                    unreachable!();
                };
                if !fields.is_empty() {
                    fields.insert("Slot".into(), Tag::Int(index as i32));
                    items.push(Tag::Compound(fields));
                }
                if items.len() > MAX_OWN_SLOTS {
                    return Err(Error::new("too many Accessories item entries"));
                }
            }
        }
        Ok(())
    }

    fn refresh_accessory_renders(&mut self) -> Result<()> {
        let mut renders = BTreeMap::new();
        for (name, tag) in &self.accessory_containers {
            if let Some(Tag::List(options)) = tag.get("render_options") {
                if renders.len().saturating_add(options.len()) > MAX_OWN_SLOTS {
                    return Err(Error::new("too many Accessories render options"));
                }
                for (index, value) in options.iter().enumerate() {
                    let Tag::Byte(value) = value else {
                        return Err(Error::new("invalid Accessories render option"));
                    };
                    renders.insert((name.clone(), index as i32), *value != 0);
                }
            }
        }
        self.render_flags = renders;
        self.render_page = self
            .render_page
            .min(self.render_flags.len().saturating_sub(1) / 5);
        Ok(())
    }

    fn accessory_settings_controls(&self) -> Vec<(String, String, [f32; 4])> {
        if !self.uses_accessories() {
            return Vec::new();
        }
        let mut controls = Vec::new();
        for (index, property) in [
            "equip_control",
            "column_amount",
            "widget_type",
            "main_widget_position",
            "side_widget_position",
            "unused_slots",
            "cosmetic",
            "group_filter",
            "group_filter_open",
            "crafting_grid",
            "filtered_groups",
        ]
        .into_iter()
        .enumerate()
        {
            let value = self
                .accessory_properties
                .get(property)
                .map(|value| match value {
                    Tag::Int(value) => value.to_string(),
                    Tag::Byte(value) => (*value != 0).to_string(),
                    Tag::List(values) => values
                        .iter()
                        .filter_map(|tag| {
                            if let Tag::String(s) = tag {
                                Some(s.to_string_lossy())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(","),
                    _ => String::new(),
                })
                .unwrap_or_else(|| "?".into());
            controls.push((
                property.into(),
                format!(
                    "{}: {value}",
                    match property {
                        "equip_control" => "Equip while",
                        "column_amount" => "Columns",
                        "widget_type" => "Panel style",
                        "main_widget_position" => "Main panel side",
                        "side_widget_position" => "Side panel side",
                        "unused_slots" => "Unused slots",
                        "cosmetic" => "Cosmetics",
                        "group_filter" => "Group filter",
                        "group_filter_open" => "Open group filter",
                        "crafting_grid" => "Crafting grid",
                        "filtered_groups" => "Groups",
                        _ => property,
                    }
                ),
                [246.0, 18.0 + index as f32 * 19.0, 120.0, 17.0],
            ));
        }
        let mut groups = self.accessory_groups.iter().collect::<Vec<_>>();
        groups.sort_by_key(|(name, (order, _, _))| (*order, *name));
        for (index, (name, _)) in groups
            .into_iter()
            .skip(self.group_page * 4)
            .take(4)
            .enumerate()
        {
            controls.push((
                format!("group:{name}"),
                format!("Group: {name}"),
                [178.0, 18.0 + index as f32 * 17.0, 60.0, 15.0],
            ));
        }
        controls
    }

    fn accessory_property_packet(&self, property: &str, value: &Tag) -> Action {
        let mut writer = Writer::new();
        writer.varint(4);
        writer.string(property);
        match value {
            Tag::Int(value) => writer.varint(*value),
            Tag::Byte(value) => writer.bool(*value != 0),
            Tag::List(values) => {
                writer.varint(values.len() as i32);
                for value in values {
                    if let Tag::String(value) = value {
                        writer.string(&value.to_string_lossy());
                    }
                }
            }
            _ => return Action::Consumed,
        }
        Action::Send(ACCESSORIES_MAIN_CHANNEL, writer.data)
    }

    pub(super) fn focused(&self) -> bool {
        self.edit_property.is_some()
    }

    pub(super) fn push_text(&mut self, text: &str) -> Action {
        if !self.focused() {
            return Action::Ignored;
        }
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            if self.edit_text.len() + ch.len_utf8() <= 8192 {
                self.edit_text.push(ch);
            }
        }
        Action::Consumed
    }

    pub(super) fn key(&mut self, key: KeyCode) -> (bool, Action) {
        if !self.focused() {
            return (false, Action::Ignored);
        }
        match key {
            KeyCode::Backspace => {
                self.edit_text.pop();
                (true, Action::Consumed)
            }
            KeyCode::Escape => {
                self.edit_property = None;
                (true, Action::Consumed)
            }
            KeyCode::Enter => {
                let property = self.edit_property.take().unwrap();
                if self.variant == Variant::SophisticatedBackpack && property == "upgrade-command" {
                    let text = self.edit_text.trim();
                    let parsed = horizon_world::nbt::parse_snbt(text);
                    let Ok((Tag::Compound(mut fields), used)) = parsed else {
                        self.command_error = Some("Enter a compound NBT command".into());
                        self.edit_property = Some(property);
                        return (true, Action::Consumed);
                    };
                    if used != text.len()
                        || !self.upgrade_items.contains_key(&self.selected_upgrade)
                    {
                        self.command_error =
                            Some("Command has trailing data or no installed upgrade".into());
                        self.edit_property = Some(property);
                        return (true, Action::Consumed);
                    }
                    fields.insert("containerId".into(), Tag::Int(self.selected_upgrade as i32));
                    self.command_error = None;
                    return (true, Self::backpack_packet(Tag::Compound(fields)));
                }
                if self.variant == Variant::SophisticatedBackpack {
                    if let Some((command, parent)) = property.split_once(':') {
                        let text = self.edit_text.trim();
                        if text.is_empty()
                            || text.bytes().any(|ch| {
                                !ch.is_ascii_lowercase()
                                    && !ch.is_ascii_digit()
                                    && !b"_./:-".contains(&ch)
                            })
                            || text.matches(':').count() > 1
                        {
                            return (true, Action::Consumed);
                        }
                        return (
                            true,
                            Self::backpack_packet(Tag::compound([
                                ("containerId", Tag::Int(self.selected_upgrade as i32)),
                                ("parentTagKey", Tag::String(parent.into())),
                                (command, Tag::String(self.edit_text.as_str().into())),
                            ])),
                        );
                    }
                }
                if self.variant == Variant::SophisticatedSettings && property == "displaySide" {
                    return (
                        true,
                        self.settings_packet(
                            "displaySide",
                            Tag::String(self.edit_text.as_str().into()),
                        ),
                    );
                }
                let value = if property == "filtered_groups" {
                    Tag::List(
                        self.edit_text
                            .split(',')
                            .map(str::trim)
                            .filter(|name| !name.is_empty())
                            .map(|name| Tag::String(name.into()))
                            .collect(),
                    )
                } else {
                    let Ok(value) = self.edit_text.parse::<i32>() else {
                        return (true, Action::Consumed);
                    };
                    if value < 0 || value as usize > MAX_OWN_SLOTS {
                        return (true, Action::Consumed);
                    }
                    Tag::Int(value)
                };
                self.accessory_properties
                    .insert(property.clone(), value.clone());
                (true, self.accessory_property_packet(&property, &value))
            }
            _ => (true, Action::Consumed),
        }
    }

    pub(super) fn payload(
        &mut self,
        channel: &str,
        bytes: &[u8],
        active_window: i32,
    ) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            ACCESSORIES_MAIN_CHANNEL => self.accessory_payload(&mut r),
            CURIOS_SYNC_STACK_CHANNEL => {
                let entity = r.i32()?;
                let id = r.string(32767)?;
                let slot = r.i32()?;
                let stack = decode_slot_767(&mut r)?;
                let handler = r.i32()?;
                let tag = r.nbt()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:sync_stack bytes"));
                }
                if slot < 0
                    || slot as usize >= MAX_OWN_SLOTS
                    || !(0..=1).contains(&handler)
                    || !matches!(tag, Tag::Compound(_))
                {
                    return Err(Error::new("invalid Curios stack delta"));
                }
                if self.target_entity != Some(entity) {
                    return Ok(false);
                }
                let key = (id, slot, handler);
                if self.curio_stacks.len() >= MAX_OWN_SLOTS && !self.curio_stacks.contains_key(&key)
                {
                    return Err(Error::new("too many Curios stack deltas"));
                }
                self.curio_stacks.insert(key.clone(), stack);
                self.curio_stack_tags.insert(key, tag);
                Ok(true)
            }
            CURIOS_GRABBED_ITEM_CHANNEL | AETHER_GRAB_CHANNEL => {
                let stack = decode_slot_767(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing grab item bytes"));
                }
                self.cursor_update = Some(stack);
                Ok(true)
            }
            CURIOS_SYNC_CURIOS_CHANNEL | CURIOS_SYNC_MODIFIERS_CHANNEL => {
                let entity = r.i32()?;
                let count = usize::try_from(r.i32()?)
                    .map_err(|_| Error::new("negative Curios type count"))?;
                if count > MAX_OWN_SLOTS || count > r.remaining() / 2 {
                    return Err(Error::new("invalid Curios type count"));
                }
                let mut tags = BTreeMap::new();
                for _ in 0..count {
                    tags.insert(r.string(32767)?, r.nbt()?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios sync list bytes"));
                }
                if self.target_entity != Some(entity) {
                    return Ok(false);
                }
                if channel == CURIOS_SYNC_CURIOS_CHANNEL {
                    let mut renders = BTreeMap::new();
                    for (id, tag) in &tags {
                        if let Some(Tag::List(values)) = tag
                            .get("Renders")
                            .and_then(|renders| renders.get("Renders"))
                        {
                            for value in values {
                                if let (Some(Tag::Int(index)), Some(Tag::Byte(render))) =
                                    (value.get("Slot"), value.get("Render"))
                                {
                                    if *index >= 0 && (*index as usize) < MAX_OWN_SLOTS {
                                        renders.insert((id.clone(), *index), *render != 0);
                                    }
                                }
                            }
                        }
                    }
                    if renders.len() > MAX_OWN_SLOTS {
                        return Err(Error::new("too many Curios render flags"));
                    }
                    self.render_page = self.render_page.min(renders.len().saturating_sub(1) / 5);
                    self.curio_tags = tags;
                    self.render_flags = renders;
                } else {
                    let mut merged = self.curio_tags.clone();
                    merged.extend(tags);
                    if merged.len() > MAX_OWN_SLOTS {
                        return Err(Error::new("too many Curios modifier types"));
                    }
                    self.curio_tags = merged;
                }
                Ok(true)
            }
            CURIOS_SYNC_DATA_CHANNEL => {
                let tag = match r.nbt()? {
                    Tag::End => Tag::Compound(Default::default()),
                    tag => tag,
                };
                if r.remaining() != 0 || !matches!(tag, Tag::Compound(_)) {
                    return Err(Error::new("invalid curios:sync_data bytes"));
                }
                for name in ["SlotData", "EntityData"] {
                    if let Some(value) = tag.get(name) {
                        if !matches!(value, Tag::List(entries) if entries.len() <= MAX_OWN_SLOTS && entries.iter().all(|entry| matches!(entry, Tag::Compound(_))))
                        {
                            return Err(Error::new("invalid Curios registry list"));
                        }
                    }
                }
                self.curio_registry = Some(tag);
                Ok(true)
            }
            CURIOS_SYNC_RENDER_CHANNEL | CURIOS_SYNC_ACTIVE_CHANNEL => {
                let entity = r.i32()?;
                let id = r.string(32767)?;
                let slot = r.i32()?;
                let val = r.bool()?;
                if r.remaining() != 0 || slot < 0 || slot as usize >= MAX_OWN_SLOTS {
                    return Err(Error::new("invalid curios flag sync bytes"));
                }
                if self.target_entity != Some(entity) {
                    return Ok(false);
                }
                let flags = if channel == CURIOS_SYNC_RENDER_CHANNEL {
                    &mut self.render_flags
                } else {
                    &mut self.active_flags
                };
                if flags.len() >= MAX_OWN_SLOTS && !flags.contains_key(&(id.clone(), slot)) {
                    return Err(Error::new("too many Curios synced flags"));
                }
                flags.insert((id, slot), val);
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
                if !(0..=4096).contains(&page) {
                    return Err(Error::new("invalid Curios page"));
                }
                self.page = page;
                Ok(true)
            }
            CURIOS_SET_ICONS_CHANNEL => {
                let count = usize::try_from(r.i32()?)
                    .map_err(|_| Error::new("negative Curios icon count"))?;
                if count > MAX_OWN_SLOTS || count > r.remaining() / 2 {
                    return Err(Error::new("invalid Curios icon count"));
                }
                let mut icons = BTreeMap::new();
                for _ in 0..count {
                    icons.insert(r.string(32767)?, r.string(32767)?);
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing curios:set_icons bytes"));
                }
                self.icons = icons;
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
                if bytes.len() > 16 * 1024 * 1024 {
                    return Err(Error::new("backpack contents exceed cache limit"));
                }
                let uuid = r.uuid()?;
                let tag = if r.bool()? { Some(r.nbt()?) } else { None };
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing sophisticatedbackpacks:backpack_contents",
                    ));
                }
                if let Some(tag) = tag {
                    if self.backpack_uuid.is_none() && self.backpack_contents_uuid == Some(uuid) {
                        let mut next = self.clone();
                        next.hydrate_backpack(&tag)?;
                        *self = next;
                    }
                    if bytes.len() > 16 * 1024 * 1024 {
                        return Err(Error::new("backpack contents exceed cache limit"));
                    }
                    while (self.backpack_contents.len() >= 32
                        && !self.backpack_contents.contains_key(&uuid))
                        || self
                            .backpack_contents_sizes
                            .values()
                            .sum::<usize>()
                            .saturating_sub(
                                self.backpack_contents_sizes
                                    .get(&uuid)
                                    .copied()
                                    .unwrap_or(0),
                            )
                            + bytes.len()
                            > 16 * 1024 * 1024
                    {
                        let evict = self
                            .backpack_contents
                            .keys()
                            .copied()
                            .find(|key| *key != uuid);
                        let Some(evict) = evict else {
                            break;
                        };
                        self.backpack_contents.remove(&evict);
                        self.backpack_contents_sizes.remove(&evict);
                    }
                    self.backpack_contents.insert(uuid, tag);
                    self.backpack_contents_sizes.insert(uuid, bytes.len());
                } else {
                    self.backpack_contents.remove(&uuid);
                    self.backpack_contents_sizes.remove(&uuid);
                }
                Ok(true)
            }
            SB_SYNC_CLIENT_INFO_CHANNEL => {
                let _slot = r.i32()?;
                let info = if r.bool()? { Some(r.nbt()?) } else { None };
                let cols_taken = r.i32()?;
                if r.remaining() != 0 {
                    return Err(Error::new(
                        "trailing sophisticatedbackpacks:sync_client_info",
                    ));
                }
                if !(0..=12).contains(&cols_taken) {
                    return Err(Error::new("invalid backpack columns"));
                }
                self.cols_taken = cols_taken;
                self.client_info = info;
                Ok(true)
            }
            SB_SYNC_CONTAINER_STACKS_CHANNEL if self.variant.is_backpack() => {
                let window = r.i32()?;
                let state_id = r.i32()?;
                let count = r.count(MAX_OWN_SLOTS + 36)?;
                let mut stacks = Vec::with_capacity(count);
                for _ in 0..count {
                    stacks.push(decode_slot_767(&mut r)?);
                }
                let carried = decode_slot_767(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing backpack container stacks"));
                }
                if window != active_window {
                    return Ok(false);
                }
                if self.sync_contents_count(count).is_none() {
                    return Err(Error::new("invalid backpack stack count"));
                }
                self.contents_update = Some((state_id, stacks, carried));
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
            Variant::SophisticatedBackpack => &[
                ("settings", "Settings"),
                ("sort", "Sort"),
                ("sort-by", "Sort by"),
                ("upgrade-prev", "Prev upgrade"),
                ("upgrade-next", "Next upgrade"),
                ("upgrade-toggle", "Enable"),
                ("upgrade-open", "Open tab"),
            ],
            Variant::SophisticatedSettings if self.settings_category == "item_display" => &[
                ("no_sort", "No sort"),
                ("memory", "Memory"),
                ("item_display", "Display"),
            ],
            Variant::SophisticatedSettings => &[
                ("no_sort", "No sort"),
                ("memory", "Memory"),
                ("item_display", "Display"),
                ("select-all", "Select all"),
                ("unselect-all", "Clear all"),
            ],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 68.0, 18.0 + idx as f32 * 18.0, 60.0, 15.0]
    }

    fn controls(&self) -> impl Iterator<Item = (&'static str, &'static str, [f32; 4], bool)> {
        let last = self.backpack_last_page();
        let has_pages = last > 0;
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
        if button == 0
            && let Some(action) = self.backpack_extra_click(point)
        {
            return action;
        }
        if button == 0 {
            if let Some((property, _, _)) = self
                .accessory_settings_controls()
                .into_iter()
                .find(|(_, _, rect)| contains(*rect, point))
            {
                if let Some(group) = property.strip_prefix("group:") {
                    let mut groups = self
                        .accessory_properties
                        .get("filtered_groups")
                        .and_then(|tag| {
                            if let Tag::List(values) = tag {
                                Some(
                                    values
                                        .iter()
                                        .filter_map(|value| {
                                            if let Tag::String(name) = value {
                                                Some(name.to_string_lossy())
                                            } else {
                                                None
                                            }
                                        })
                                        .collect::<BTreeSet<_>>(),
                                )
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    if !groups.remove(group) {
                        groups.insert(group.into());
                    }
                    let value = Tag::List(
                        groups
                            .into_iter()
                            .map(|name| Tag::String(name.as_str().into()))
                            .collect(),
                    );
                    self.accessory_properties
                        .insert("filtered_groups".into(), value.clone());
                    return self.accessory_property_packet("filtered_groups", &value);
                }
                match self.accessory_properties.get(&property).cloned() {
                    Some(Tag::Byte(value)) => {
                        let value = Tag::Byte(i8::from(value == 0));
                        self.accessory_properties
                            .insert(property.clone(), value.clone());
                        return self.accessory_property_packet(&property, &value);
                    }
                    Some(Tag::Int(value)) if property == "equip_control" => {
                        let value = Tag::Int((value + 1).rem_euclid(3));
                        self.accessory_properties
                            .insert(property.clone(), value.clone());
                        return self.accessory_property_packet(&property, &value);
                    }
                    value => {
                        self.edit_text = match value {
                            Some(Tag::Int(value)) => value.to_string(),
                            Some(Tag::List(values)) => values
                                .iter()
                                .filter_map(|value| {
                                    if let Tag::String(name) = value {
                                        Some(name.to_string_lossy())
                                    } else {
                                        None
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(","),
                            _ => String::new(),
                        };
                        self.edit_property = Some(property);
                        return Action::Consumed;
                    }
                }
            }
        }
        self.edit_property = None;
        if self.variant == Variant::SophisticatedSettings && button <= 1 {
            if let Some(own) = self.backpack_visible().find(|&own| {
                self.slot_position(own_slot_id(own))
                    .is_some_and(|(x, y)| contains([x, y, 16.0, 16.0], point))
            }) {
                self.settings_slot = own;
                let selected = self
                    .selected_settings
                    .entry(self.settings_category)
                    .or_default();
                let remove = button == 1
                    || (self.settings_category != "item_display" && selected.contains(&own));
                if remove {
                    selected.remove(&own);
                } else {
                    selected.insert(own);
                }
                return self.settings_packet(
                    if remove { "unselectSlot" } else { "selectSlot" },
                    Tag::Int(own as i32),
                );
            }
        }
        if button != 0 {
            return Action::Ignored;
        }
        for (index, ((id, slot), _)) in self
            .render_flags
            .iter()
            .skip(self.render_page * 5)
            .take(5)
            .enumerate()
        {
            if contains([178.0, 90.0 + index as f32 * 16.0, 60.0, 15.0], point) {
                let mut writer = Writer::new();
                if self.uses_accessories() {
                    writer.varint(2);
                    writer.bool(self.target_entity.is_some());
                    if let Some(entity) = self.target_entity {
                        writer.varint(entity);
                    }
                    writer.string(id);
                    writer.varint(*slot);
                    return Action::Send(ACCESSORIES_MAIN_CHANNEL, writer.data);
                }
                writer.string(id);
                writer.i32(*slot);
                return Action::Send(CURIOS_TOGGLE_RENDER_CHANNEL, writer.data);
            }
        }
        if self.backpack_last_page() > 0 {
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
                    (Variant::SophisticatedBackpack, "sort") => Self::backpack_packet(
                        Tag::compound([("action", Tag::String("sort".into()))]),
                    ),
                    (Variant::SophisticatedBackpack, "sort-by") => {
                        self.sort_by = (self.sort_by + 1) % 4;
                        Self::backpack_packet(Tag::compound([(
                            "sortBy",
                            Tag::String(["name", "mod", "count", "tags"][self.sort_by].into()),
                        )]))
                    }
                    (Variant::SophisticatedBackpack, "upgrade-prev") => {
                        self.selected_upgrade = self.selected_upgrade.saturating_sub(1);
                        self.upgrade_recipes.clear();
                        Action::Consumed
                    }
                    (Variant::SophisticatedBackpack, "upgrade-next") => {
                        self.selected_upgrade =
                            (self.selected_upgrade + 1).min(self.upg_slots.saturating_sub(1));
                        self.upgrade_recipes.clear();
                        Action::Consumed
                    }
                    (Variant::SophisticatedBackpack, "upgrade-toggle") if self.upg_slots > 0 => {
                        let enabled = self
                            .upgrade_enabled
                            .entry(self.selected_upgrade)
                            .or_insert(true);
                        *enabled = !*enabled;
                        Self::backpack_packet(Tag::compound([
                            ("upgradeSlot", Tag::Int(self.selected_upgrade as i32)),
                            ("upgradeEnabled", Tag::Byte(i8::from(*enabled))),
                        ]))
                    }
                    (Variant::SophisticatedBackpack, "upgrade-open") if self.upg_slots > 0 => {
                        Self::backpack_packet(Tag::compound([(
                            "openTabId",
                            Tag::Int(self.selected_upgrade as i32),
                        )]))
                    }
                    (Variant::SophisticatedSettings, "no_sort") => {
                        self.settings_category = "no_sort";
                        Action::Consumed
                    }
                    (Variant::SophisticatedSettings, "memory") => {
                        self.settings_category = "memory";
                        Action::Consumed
                    }
                    (Variant::SophisticatedSettings, "item_display") => {
                        self.settings_category = "item_display";
                        Action::Consumed
                    }
                    (Variant::SophisticatedSettings, "select-all") => {
                        self.selected_settings
                            .insert(self.settings_category, (0..self.own_slots).collect());
                        self.settings_packet("action", Tag::String("selectAll".into()))
                    }
                    (Variant::SophisticatedSettings, "unselect-all") => {
                        self.selected_settings.remove(self.settings_category);
                        self.settings_packet("action", Tag::String("unselectAll".into()))
                    }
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

    fn backpack_packet(tag: Tag) -> Action {
        let mut writer = Writer::new();
        writer.bool(true);
        writer.nbt(&tag);
        Action::Send(SB_SETTINGS_ACTION_CHANNEL, writer.data)
    }

    fn settings_packet(&self, key: &str, value: Tag) -> Action {
        Self::backpack_packet(Tag::compound([
            ("categoryName", Tag::String(self.settings_category.into())),
            (key, value),
        ]))
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "own_slots": self.own_slots,
            "page": self.page,
            "target_entity": self.target_entity,
            "backpack_pos": self.backpack_pos,
            "cols_taken": self.cols_taken,
            "local_page": self.backpack_page, "local_pages": self.backpack_last_page()+1,
            "curio_types": self.curio_tags.keys().collect::<Vec<_>>(),
            "render_flags": self.render_flags.iter().map(|((id,slot),render)| json!({"id":id,"slot":slot,"render":render})).collect::<Vec<_>>(),
            "settings_category": self.settings_category, "selected_settings": self.selected_settings,
            "selected_upgrade": self.selected_upgrade, "sort_by": self.sort_by,
            "upgrade_metadata":self.upgrade_items.iter().map(|(slot, item)| json!({"slot":slot,"item":horizon_client::scoreboard::tag_to_json(item)})).collect::<Vec<_>>(),
            "command_error": self.command_error, "command_text":self.edit_text,
            "curio_types_metadata":self.curio_tags.iter().map(|(id, tag)| json!({"id":id,"data":horizon_client::scoreboard::tag_to_json(tag)})).collect::<Vec<_>>(),
            "accessory_containers":self.accessory_containers.iter().map(|(id, tag)| json!({"id":id,"data":horizon_client::scoreboard::tag_to_json(tag)})).collect::<Vec<_>>(),
            "curio_stack_updates":self.curio_stacks.iter().map(|((id,slot,handler),stack)| json!({"id":id,"slot":slot,"handler":handler,"item":stack.as_ref().map(|stack| stack.item),"count":stack.as_ref().map(|stack| stack.count)})).collect::<Vec<_>>(),
            "curio_registry":self.curio_registry.as_ref().map(horizon_client::scoreboard::tag_to_json),
            "accessory_slot_types":self.accessory_slot_types,"accessory_groups":self.accessory_groups,
            "accessory_entity_slots":self.accessory_entity_slots,"accessory_extra_properties":self.accessory_extra_properties,
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut nodes = self
            .controls()
            .map(|(id, label, [x, y, w, h], enabled)| Node {
                id: format!("{}-{id}", self.variant.id()),
                kind: Kind::Button,
                label: Some(label.to_owned()),
                rect: [ox + x, oy + y, w, h],
                enabled,
            })
            .collect::<Vec<_>>();
        for (index, ((id, slot), render)) in self
            .render_flags
            .iter()
            .skip(self.render_page * 5)
            .take(5)
            .enumerate()
        {
            nodes.push(Node {
                id: format!("{}-render-{id}-{slot}", self.variant.id()),
                kind: Kind::Button,
                label: Some(format!("{id} {slot}: {render}")),
                rect: [ox + 178.0, oy + 90.0 + index as f32 * 16.0, 60.0, 15.0],
                enabled: true,
            });
        }
        for (id, label, [x, y, w, h]) in self.backpack_extra_controls() {
            nodes.push(Node {
                id: format!("{}-{id}", self.variant.id()),
                kind: if id == "upgrade-command"
                    && self.edit_property.as_deref() == Some("upgrade-command")
                {
                    Kind::Field
                } else {
                    Kind::Button
                },
                label: Some(label),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        for (property, label, [x, y, w, h]) in self.accessory_settings_controls() {
            nodes.push(Node {
                id: format!("{}-property-{property}", self.variant.id()),
                kind: if self.edit_property.as_deref() == Some(&property) {
                    Kind::Field
                } else {
                    Kind::Button
                },
                label: Some(label),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        nodes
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
        for (_, label, [x, y, w, h]) in self.backpack_extra_controls() {
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffaaaaaa);
            batch.text(atlas, &label, ox + x + 2.0, oy + y + 3.0, 0xff202020, false);
        }
        if self.variant.is_backpack() && self.focused() {
            batch.text(
                atlas,
                &self
                    .edit_text
                    .chars()
                    .rev()
                    .take(30)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>(),
                ox + 178.0,
                oy + 214.0,
                0xff202020,
                false,
            );
        }

        if let Some(error) = &self.command_error {
            batch.text(atlas, error, ox + 178.0, oy + 234.0, 0xffcc3333, false);
        }
        for (property, label, [x, y, w, h]) in self.accessory_settings_controls() {
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffaaaaaa);
            let text = if self.edit_property.as_deref() == Some(&property) {
                &self.edit_text
            } else {
                &label
            };
            batch.text(atlas, text, ox + x + 2.0, oy + y + 3.0, 0xff202020, false);
        }
        for (index, ((id, slot), render)) in self
            .render_flags
            .iter()
            .skip(self.render_page * 5)
            .take(5)
            .enumerate()
        {
            let y = oy + 90.0 + index as f32 * 16.0;
            recessed_panel(batch, atlas, [ox + 178.0, y, 60.0, 15.0], 0xffaaaaaa);
            batch.text(
                atlas,
                &format!("{id} {slot}: {}", if *render { "On" } else { "Off" }),
                ox + 180.0,
                y + 3.0,
                0xff202020,
                false,
            );
        }
        if self.variant == Variant::SophisticatedSettings {
            if let Some(selected) = self.selected_settings.get(self.settings_category) {
                for &own in selected {
                    if let Some((x, y)) = self.slot_position(own_slot_id(own)) {
                        batch.fill(atlas, ox + x, oy + y, 16.0, 2.0, 0xff55cc55);
                    }
                }
            }
        }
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
            w.i16(2);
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
        w.i16(0); // Block context.
        w.i64(pack_block_pos([10, 64, 10]));
        w.bool(true); // Linked storage snapshot.
        w.uuid(0x99);
        w.varlong(1);
        w.nbt(&Tag::End);
        w.nbt(&Tag::String("Pack".into()));
        w.varint(inventory);
        w.varint(upgrades);
        w.varint(0);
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

    #[test]
    fn curios_named_render_controls_keep_int_counts_and_reject_foreign_entities() {
        let mut menu = State::open("curios:curios_container", &[])
            .unwrap()
            .unwrap();
        menu.set_player_entity(17);
        let renders = Tag::compound([
            (
                "Renders",
                Tag::List(vec![Tag::compound([
                    ("Slot", Tag::Int(2)),
                    ("Render", Tag::Byte(1)),
                ])]),
            ),
            ("Size", Tag::Int(3)),
        ]);
        let tag = Tag::compound([("Renders", renders)]);
        let mut packet = Writer::new();
        packet.i32(17);
        packet.i32(1);
        packet.string("ring");
        packet.nbt(&tag);
        menu.payload(CURIOS_SYNC_CURIOS_CHANNEL, &packet.data, 5)
            .unwrap();
        assert_eq!(menu.render_flags.get(&("ring".into(), 2)), Some(&true));
        let Action::Send(CURIOS_TOGGLE_RENDER_CHANNEL, bytes) = menu.click((179.0, 91.0), 0, 5)
        else {
            panic!("missing named render toggle");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.string(32767).unwrap(), "ring");
        assert_eq!(reader.i32().unwrap(), 2);
        assert_eq!(reader.remaining(), 0);
        let mut update = Writer::new();
        update.i32(99);
        update.string("ring");
        update.i32(2);
        update.bool(false);
        assert!(
            !menu
                .payload(CURIOS_SYNC_RENDER_CHANNEL, &update.data, 5)
                .unwrap()
        );
        assert_eq!(menu.render_flags.get(&("ring".into(), 2)), Some(&true));
        let mut trailing = packet.data;
        trailing.push(0);
        assert!(
            menu.payload(CURIOS_SYNC_CURIOS_CHANNEL, &trailing, 5)
                .is_err()
        );
        assert_eq!(menu.render_flags.len(), 1);
    }

    #[test]
    fn large_accessory_pages_do_not_cover_crafting_armor_or_player_slots() {
        for id in [
            "accessories:original_menu",
            "accessories:experimental_menu",
            "curios:curios_container",
            "l2tabs:curios",
        ] {
            let mut menu = State::open(id, &fixture_extra(id).unwrap())
                .unwrap()
                .unwrap();
            assert!(
                menu.sync_contents_count(240 + menu.wire_slot_count() - menu.slot_count())
                    .is_some()
            );
            let mut seen = BTreeSet::new();
            for page in 0..=menu.backpack_last_page() {
                menu.backpack_page = page;
                let mut slots = (0..36)
                    .chain((0..menu.slot_count()).map(own_slot_id))
                    .collect::<Vec<_>>();
                menu.filter_slots(&mut slots);
                let positions = slots
                    .iter()
                    .map(|&slot| (slot, menu.slot_position(slot).unwrap()))
                    .collect::<Vec<_>>();
                for (i, &(slot, (x, y))) in positions.iter().enumerate() {
                    for &(other, (xx, yy)) in &positions[i + 1..] {
                        assert!(
                            x + 16.0 <= xx || xx + 16.0 <= x || y + 16.0 <= yy || yy + 16.0 <= y,
                            "{id}: {slot} overlaps {other}"
                        );
                    }
                    if let Some(own) = own_slot_index(slot) {
                        seen.insert(own);
                    }
                }
            }
            assert_eq!(seen.len(), menu.slot_count());
        }
    }

    #[test]
    fn backpack_settings_select_visible_slot_in_exact_named_category() {
        let mut menu = State::open(
            "sophisticatedbackpacks:settings",
            &linked_backpack_extra(210, 0),
        )
        .unwrap()
        .unwrap();
        menu.backpack_page = 2;
        let Action::Send(SB_SETTINGS_ACTION_CHANNEL, bytes) = menu.click((9.0, 19.0), 0, 4) else {
            panic!("missing settings slot");
        };
        let mut reader = Reader::new(&bytes);
        assert!(reader.bool().unwrap());
        let tag = reader.nbt().unwrap();
        assert_eq!(
            tag.get("categoryName"),
            Some(&Tag::String("no_sort".into()))
        );
        assert_eq!(tag.get("selectSlot"), Some(&Tag::Int(126)));
        assert_eq!(reader.remaining(), 0);
        let Action::Send(SB_SETTINGS_ACTION_CHANNEL, bytes) = menu.click((9.0, 19.0), 1, 4) else {
            panic!("missing unselect");
        };
        let mut reader = Reader::new(&bytes);
        reader.bool().unwrap();
        assert_eq!(
            reader.nbt().unwrap().get("unselectSlot"),
            Some(&Tag::Int(126))
        );
    }

    #[test]
    fn backpack_custom_stack_sync_is_atomic_and_rejects_stale_windows() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(27, 1),
        )
        .unwrap()
        .unwrap();
        let mut packet = Writer::new();
        packet.i32(4);
        packet.i32(91);
        packet.varint(64);
        for _ in 0..64 {
            packet.varint(0);
        }
        packet.varint(0);
        assert!(
            !menu
                .payload(SB_SYNC_CONTAINER_STACKS_CHANNEL, &packet.data, 5)
                .unwrap()
        );
        assert!(menu.take_contents_update().is_none());
        let mut bad = packet.data.clone();
        bad.push(9);
        assert!(
            menu.payload(SB_SYNC_CONTAINER_STACKS_CHANNEL, &bad, 4)
                .is_err()
        );
        assert!(menu.take_contents_update().is_none());
        assert!(
            menu.payload(SB_SYNC_CONTAINER_STACKS_CHANNEL, &packet.data, 4)
                .unwrap()
        );
        let (state, stacks, carried) = menu.take_contents_update().unwrap();
        assert_eq!((state, stacks.len()), (91, 64));
        assert!(carried.is_none());
        assert!(menu.payload(CURIOS_GRABBED_ITEM_CHANNEL, &[0], 4).unwrap());
        assert!(matches!(menu.take_cursor_update(), Some(None)));
        let mut info = Writer::new();
        info.i32(0);
        info.bool(false);
        info.i32(3);
        info.u8(1);
        let previous = menu.cols_taken;
        assert!(
            menu.payload(SB_SYNC_CLIENT_INFO_CHANNEL, &info.data, 4)
                .is_err()
        );
        assert_eq!(menu.cols_taken, previous);
    }

    #[test]
    fn accessories_sync_data_uses_descriptor_lists_and_keeps_failed_replacements_atomic() {
        // beta.54 SyncData: list<SlotType>, entity map, list<SlotGroup>, names, property map.
        let mut menu = State::open(
            "accessories:experimental_menu",
            &fixture_extra("accessories:experimental_menu").unwrap(),
        )
        .unwrap()
        .unwrap();
        let mut packet = Writer::new();
        packet.varint(2);
        packet.varint(1);
        packet.string("ring");
        packet.bool(true);
        packet.string("slot.custom.ring");
        packet.string("accessories:gui/slot/ring");
        packet.i32(-4);
        packet.i32(2);
        packet.varint(1);
        packet.string("accessories:tag");
        packet.string("DEFAULT");
        packet.varint(1);
        packet.string("minecraft:player");
        packet.varint(1);
        packet.string("ring");
        packet.varint(1);
        packet.string("jewelry");
        packet.i32(17);
        packet.varint(1);
        packet.string("ring");
        packet.string("accessories:gui/group/jewelry");
        packet.varint(1);
        packet.string("jewelry");
        packet.varint(1);
        packet.string("ring");
        for flag in [true, false, true, false] {
            packet.bool(flag);
        }
        assert!(
            menu.payload(ACCESSORIES_MAIN_CHANNEL, &packet.data, 1)
                .unwrap()
        );
        assert_eq!(
            menu.accessory_slot_types["ring"]["translation"],
            "slot.custom.ring"
        );
        assert_eq!(menu.accessory_slot_types["ring"]["order"], -4);
        assert_eq!(menu.accessory_groups["jewelry"].0, 17);
        assert_eq!(menu.accessory_entity_slots["minecraft:player"], ["ring"]);
        assert_eq!(
            menu.accessory_extra_properties["ring"],
            [true, false, true, false]
        );
        assert!(menu.unique_groups.contains("jewelry"));
        let before = menu.status();
        let mut bad = packet.data.clone();
        bad.push(0);
        assert!(menu.payload(ACCESSORIES_MAIN_CHANNEL, &bad, 1).is_err());
        assert_eq!(menu.status(), before);
        let Action::Send(ACCESSORIES_MAIN_CHANNEL, bytes) = menu.click((179.0, 19.0), 0, 1) else {
            panic!("missing group selection");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.varint().unwrap(), 4);
        assert_eq!(reader.string(32767).unwrap(), "filtered_groups");
        assert_eq!(reader.varint().unwrap(), 1);
        assert_eq!(reader.string(32767).unwrap(), "jewelry");
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn backpack_contexts_use_signed_shorts_and_foreign_contexts_have_no_inventory_boolean() {
        for context in 0..=5 {
            let mut packet = Writer::new();
            packet.i16(context);
            if context >= 4 {
                packet.i32(91);
            }
            if context <= 1 {
                packet.i64(pack_block_pos([12, 70, -3]));
            } else {
                packet.string("offhand");
                packet.string("");
                packet.i32(0);
                if context < 4 {
                    packet.bool(false);
                }
            }
            if context % 2 == 1 {
                packet.i32(6);
                packet.bool(true);
            }
            packet.bool(false);
            let menu = State::open("sophisticatedbackpacks:backpack", &packet.data)
                .unwrap()
                .unwrap();
            assert_eq!(menu.backpack_host_slot(), (context == 2).then_some(504));
            assert_eq!(
                menu.backpack_block_pos(),
                (context == 0).then_some([12, 70, -3])
            );
            assert_eq!(menu.backpack_subslot, (context % 2 == 1).then_some(6));
            if context >= 4 {
                assert_eq!(menu.target_entity, Some(91));
            }
            packet.u8(0);
            assert!(
                State::open("sophisticatedbackpacks:backpack", &packet.data)
                    .unwrap()
                    .is_err()
            );
        }
    }

    #[test]
    fn backpack_tier_layout_and_columns_preserve_real_upgrade_and_player_wire_slots() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &fixture_extra("sophisticatedbackpacks:backpack").unwrap(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(menu.backpack_host_slot(), Some(4));
        assert!(menu.set_backpack_item_layout(
            "sophisticatedbackpacks:diamond_backpack",
            None,
            None,
            Some(1)
        ));
        assert_eq!((menu.inv_slots, menu.upg_slots), (99, 5));
        assert_eq!(menu.incoming_slot(99), Some(9));
        assert_eq!(menu.incoming_slot(99 + 27), Some(0));
        assert_eq!(menu.incoming_slot(99 + 36), Some(own_slot_id(99)));
        assert!(menu.set_backpack_item_layout(
            "sophisticatedbackpacks:backpack",
            Some(18),
            Some(3),
            Some(0)
        ));
        assert_eq!((menu.inv_slots, menu.upg_slots), (18, 3));
        let previous = (menu.inv_slots, menu.upg_slots);
        assert!(!menu.set_backpack_item_layout(
            "sophisticatedbackpacks:backpack",
            Some(18),
            Some(3),
            Some(13)
        ));
        assert_eq!((menu.inv_slots, menu.upg_slots), previous);
        menu.set_backpack_preferences(Some(2), Some(3));
        assert_eq!((menu.selected_upgrade, menu.sort_by), (2, 3));
        menu.set_backpack_preferences(Some(100), Some(4));
        assert_eq!((menu.selected_upgrade, menu.sort_by), (2, 3));
    }

    #[test]
    fn backpack_stonecutter_recipe_selection_sends_the_supplied_server_ordinal() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(27, 1),
        )
        .unwrap()
        .unwrap();
        assert_eq!(menu.sync_contents_count(27 + 36 + 1 + 2), Some(30));
        menu.sync_upgrade_names(vec![Some(
            "sophisticatedbackpacks:stonecutter_upgrade".into(),
        )]);
        assert_eq!(
            menu.upgrade_recipe_source(),
            Some((own_slot_id(28), "minecraft:stonecutting"))
        );
        let mut stack = Writer::new();
        stack.varint(1);
        stack.varint(7);
        stack.varint(0);
        stack.varint(0);
        let result = decode_slot_767(&mut Reader::new(&stack.data))
            .unwrap()
            .unwrap();
        menu.set_upgrade_recipes(vec![(4, "Polished stone".into(), result)]);
        let Action::Send(SB_SETTINGS_ACTION_CHANNEL, bytes) = menu.click((179.0, 19.0), 0, 1)
        else {
            panic!("missing recipe selection");
        };
        let mut reader = Reader::new(&bytes);
        assert!(reader.bool().unwrap());
        let tag = reader.nbt().unwrap();
        assert_eq!(tag.get("containerId"), Some(&Tag::Int(0)));
        assert_eq!(tag.get("selectedRecipeIndex"), Some(&Tag::Int(4)));
        assert_eq!(reader.remaining(), 0);
        menu.sync_upgrade_names(vec![Some("sophisticatedbackpacks:crafting_upgrade".into())]);
        assert!(menu.upgrade_recipe_source().is_none());
        assert!(menu.upgrade_recipes.is_empty());
    }

    #[test]
    fn backpack_contents_apply_only_to_the_matching_host_uuid() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &fixture_extra("sophisticatedbackpacks:backpack").unwrap(),
        )
        .unwrap()
        .unwrap();
        let mut packet = Writer::new();
        packet.uuid(12);
        packet.bool(true);
        packet.nbt(&Tag::compound([(
            "settings",
            Tag::compound([(
                "no_sort",
                Tag::compound([("selectedSlots", Tag::IntArray(vec![3]))]),
            )]),
        )]));
        menu.set_backpack_contents_uuid(11).unwrap();
        menu.payload(SB_BACKPACK_CONTENTS_CHANNEL, &packet.data, 1)
            .unwrap();
        assert!(!menu.selected_settings.contains_key("no_sort"));
        menu.set_backpack_contents_uuid(12).unwrap();
        assert_eq!(menu.selected_settings["no_sort"], BTreeSet::from([3]));
        let mut malformed = packet.data;
        malformed.push(0);
        let before = menu.selected_settings.clone();
        assert!(
            menu.payload(SB_BACKPACK_CONTENTS_CHANNEL, &malformed, 1)
                .is_err()
        );
        assert_eq!(menu.selected_settings, before);
    }

    #[test]
    fn backpack_command_editor_preserves_types_and_uses_actual_selected_container() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(27, 2),
        )
        .unwrap()
        .unwrap();
        menu.sync_upgrade_names(vec![
            None,
            Some("sophisticatedbackpacks:alchemy_upgrade".into()),
        ]);
        menu.selected_upgrade = 1;
        menu.edit_property = Some("upgrade-command".into());
        menu.edit_text = "{containerId:99,slot:2,condition:hurt,value:0.75f}".into();
        let (true, Action::Send(SB_SETTINGS_ACTION_CHANNEL, bytes)) = menu.key(KeyCode::Enter)
        else {
            panic!("missing typed command");
        };
        let mut reader = Reader::new(&bytes);
        assert!(reader.bool().unwrap());
        let tag = reader.nbt().unwrap();
        assert_eq!(tag.get("containerId"), Some(&Tag::Int(1)));
        assert_eq!(tag.get("value"), Some(&Tag::Float(0.75f32.to_bits())));
        assert_eq!(reader.remaining(), 0);
        menu.edit_property = Some("upgrade-command".into());
        menu.edit_text = "{slot:2} garbage".into();
        assert!(matches!(menu.key(KeyCode::Enter), (true, Action::Consumed)));
        assert!(menu.focused());
    }

    #[test]
    fn multiple_converter_child_spans_follow_installed_upgrade_slot_order() {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(27, 3),
        )
        .unwrap()
        .unwrap();
        menu.sync_contents_count(27 + 36 + 3 + 4 + 2 + 2).unwrap();
        menu.sync_upgrade_names(vec![
            Some("sophisticatedbackpacks:tank_upgrade".into()),
            Some("sophisticatedbackpacks:stonecutter_upgrade".into()),
            Some("sophisticatedbackpacks:stonecutter_upgrade".into()),
        ]);
        assert_eq!(
            menu.upgrade_recipe_sources(),
            [
                (1, own_slot_id(34), "minecraft:stonecutting"),
                (2, own_slot_id(36), "minecraft:stonecutting")
            ]
        );
        menu.sync_upgrade_names(vec![
            Some("sophisticatedbackpacks:filter_upgrade".into()),
            Some("sophisticatedbackpacks:stonecutter_upgrade".into()),
            Some("sophisticatedbackpacks:stonecutter_upgrade".into()),
        ]);
        assert!(menu.upgrade_recipe_sources().is_empty());
    }

    #[test]
    fn aether_additional_slots_are_paged_outside_player_and_native_slots() {
        let mut menu = State::open("aether:accessories", &[]).unwrap().unwrap();
        menu.sync_contents_count(41 + 113).unwrap();
        let mut seen = BTreeSet::new();
        for page in 0..=menu.backpack_last_page() {
            menu.backpack_page = page;
            for own in menu.backpack_visible() {
                let (x, y) = menu.slot_position(own_slot_id(own)).unwrap();
                assert!(x >= 382.0 && x + 16.0 <= menu.variant.size().0);
                assert!(y + 16.0 <= 108.0);
                seen.insert(own);
            }
        }
        assert_eq!(seen, (13..113).collect());
    }

    fn upgrade_item(id: &str, slot: i32, count: i32, enabled: Option<i8>) -> Tag {
        let mut components = vec![(
            "sophisticatedcore:upgrade_marker",
            Tag::String("kept".into()),
        )];
        if let Some(enabled) = enabled {
            components.push(("sophisticatedcore:enabled", Tag::Byte(enabled)));
        }
        Tag::compound([
            ("id", Tag::String(id.into())),
            ("Slot", Tag::Int(slot)),
            ("count", Tag::Int(count)),
            ("components", Tag::compound(components)),
        ])
    }

    fn backpack_with_stonecutter_recipes() -> State {
        let mut menu = State::open(
            "sophisticatedbackpacks:backpack",
            &linked_backpack_extra(27, 2),
        )
        .unwrap()
        .unwrap();
        menu.sync_upgrade_items(vec![
            Some(upgrade_item(
                "sophisticatedbackpacks:stonecutter_upgrade",
                0,
                1,
                None,
            )),
            Some(upgrade_item(
                "sophisticatedbackpacks:pickup_upgrade",
                1,
                1,
                None,
            )),
        ])
        .unwrap();
        let mut stack = Writer::new();
        stack.varint(1);
        stack.varint(7);
        stack.varint(0);
        stack.varint(0);
        let result = decode_slot_767(&mut Reader::new(&stack.data))
            .unwrap()
            .unwrap();
        menu.set_upgrade_recipes(vec![(4, "Polished stone".into(), result)]);
        assert_eq!(menu.upgrade_recipes.len(), 1);
        menu
    }

    #[test]
    fn sync_upgrade_items_with_same_id_and_components_but_other_slot_and_count_keeps_recipes() {
        let mut menu = backpack_with_stonecutter_recipes();
        menu.sync_upgrade_items(vec![
            Some(upgrade_item(
                "sophisticatedbackpacks:stonecutter_upgrade",
                9,
                64,
                None,
            )),
            Some(upgrade_item(
                "sophisticatedbackpacks:pickup_upgrade",
                12,
                3,
                None,
            )),
        ])
        .unwrap();
        assert_eq!(menu.upgrade_recipes.len(), 1);
        assert_eq!(menu.upgrade_items.len(), 2);
    }

    #[test]
    fn sync_upgrade_items_with_changed_components_resets_recipes_and_enabled_flags() {
        let mut menu = backpack_with_stonecutter_recipes();
        assert_eq!(menu.upgrade_enabled.get(&0), Some(&true));
        menu.sync_upgrade_items(vec![
            Some(upgrade_item(
                "sophisticatedbackpacks:stonecutter_upgrade",
                0,
                1,
                Some(0),
            )),
            Some(upgrade_item(
                "sophisticatedbackpacks:pickup_upgrade",
                1,
                1,
                None,
            )),
        ])
        .unwrap();
        assert!(menu.upgrade_recipes.is_empty());
        assert_eq!(menu.upgrade_enabled.get(&0), Some(&false));
        assert_eq!(menu.upgrade_enabled.get(&1), Some(&true));
    }

    #[test]
    fn sync_upgrade_items_with_changed_item_id_or_emptied_slot_resets_recipes() {
        let mut menu = backpack_with_stonecutter_recipes();
        menu.sync_upgrade_items(vec![
            Some(upgrade_item(
                "sophisticatedbackpacks:crafting_upgrade",
                0,
                1,
                None,
            )),
            Some(upgrade_item(
                "sophisticatedbackpacks:pickup_upgrade",
                1,
                1,
                None,
            )),
        ])
        .unwrap();
        assert!(menu.upgrade_recipes.is_empty());
        let mut menu = backpack_with_stonecutter_recipes();
        menu.sync_upgrade_items(vec![
            Some(upgrade_item(
                "sophisticatedbackpacks:stonecutter_upgrade",
                0,
                1,
                None,
            )),
            None,
        ])
        .unwrap();
        assert!(menu.upgrade_recipes.is_empty());
        assert_eq!(menu.upgrade_items.len(), 1);
    }

    #[test]
    fn sync_upgrade_items_rejects_wrong_count_and_leaves_state_untouched() {
        let mut menu = backpack_with_stonecutter_recipes();
        assert!(menu.sync_upgrade_items(Vec::new()).is_err());
        assert!(
            menu.sync_upgrade_items(vec![
                None,
                None,
                Some(upgrade_item("a:b", 2, 1, None))
            ])
            .is_err()
        );
        assert_eq!(menu.upgrade_recipes.len(), 1);
        assert_eq!(menu.upgrade_items.len(), 2);
    }

    #[test]
    fn sync_upgrade_items_rejects_items_without_an_id_or_that_are_not_compounds() {
        let mut menu = backpack_with_stonecutter_recipes();
        assert!(
            menu.sync_upgrade_items(vec![Some(Tag::compound([("Slot", Tag::Int(0))])), None])
                .is_err()
        );
        assert!(
            menu.sync_upgrade_items(vec![Some(Tag::Int(1)), None])
                .is_err()
        );
        assert_eq!(menu.upgrade_recipes.len(), 1);
    }
}
