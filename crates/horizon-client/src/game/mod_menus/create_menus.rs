//! Create, Create: Big Cannons (ammo container), Create Ore Excavation, and
//! Simulated (linked typewriter) menus.

use super::ae2::Click;
use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    items::ItemStack,
    menu::Input,
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::{Component, Stack, WirePatch, component, component_bytes_767, decode_slot_767},
};
use horizon_world::nbt::{JavaString, Tag};
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

pub(super) const LOGISTICS_STOCK_RESPONSE_CHANNEL: &str = "create:logistics_stock_response";
pub(super) const VEINS_INFO_CHANNEL: &str = "createoreexcavation:veins_info";
pub(super) const REDSTONE_REQUESTER_EFFECT_CHANNEL: &str = "create:redstone_requester_effect";

pub(super) const CLEAR_CONTAINER_CHANNEL: &str = "create:clear_container";
const TOOLBOX_DISPOSE_ALL_CHANNEL: &str = "create:toolbox_dispose_all";
const LOGISTICS_STOCK_REQUEST_CHANNEL: &str = "create:logistics_stock_request";
const LOCK_STOCK_KEEPER_CHANNEL: &str = "create:lock_stock_keeper";
const CBC_NEOFORGE_CHANNEL: &str = "createbigcannons:neoforge_packet";
const TYPEWRITER_DISCONNECT_CHANNEL: &str = "simulated:typewriter_disconnect_user";
const MIN_TRACER_SPACING: i32 = 1;
const MAX_TRACER_SPACING: i32 = 6;

pub(super) const IDS: [&str; 17] = [
    "create:schematic_table",
    "create:schematicannon",
    "create:filter",
    "create:attribute_filter",
    "create:package_filter",
    "create:crafting_blueprint",
    "create:linked_controller",
    "create:toolbox",
    "create:schedule",
    "create:stock_keeper_category",
    "create:stock_keeper_request",
    "create:package_port",
    "create:redstone_requester",
    "create:factory_panel_set_item",
    "createbigcannons:autocannon_ammo_container",
    "simulated:linked_typewriter",
    "createoreexcavation:vein_atlas",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    SchematicTable,
    Schematicannon,
    Filter,
    AttributeFilter,
    PackageFilter,
    CraftingBlueprint,
    LinkedController,
    Toolbox,
    Schedule,
    StockKeeperCategory,
    StockKeeperRequest,
    PackagePort,
    RedstoneRequester,
    FactoryPanelSetItem,
    AutocannonAmmoContainer,
    LinkedTypewriter,
    VeinAtlas,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "create:schematic_table" => Self::SchematicTable,
            "create:schematicannon" => Self::Schematicannon,
            "create:filter" => Self::Filter,
            "create:attribute_filter" => Self::AttributeFilter,
            "create:package_filter" => Self::PackageFilter,
            "create:crafting_blueprint" => Self::CraftingBlueprint,
            "create:linked_controller" => Self::LinkedController,
            "create:toolbox" => Self::Toolbox,
            "create:schedule" => Self::Schedule,
            "create:stock_keeper_category" => Self::StockKeeperCategory,
            "create:stock_keeper_request" => Self::StockKeeperRequest,
            "create:package_port" => Self::PackagePort,
            "create:redstone_requester" => Self::RedstoneRequester,
            "create:factory_panel_set_item" => Self::FactoryPanelSetItem,
            "createbigcannons:autocannon_ammo_container" => Self::AutocannonAmmoContainer,
            "simulated:linked_typewriter" => Self::LinkedTypewriter,
            "createoreexcavation:vein_atlas" => Self::VeinAtlas,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::SchematicTable => "create:schematic_table",
            Self::Schematicannon => "create:schematicannon",
            Self::Filter => "create:filter",
            Self::AttributeFilter => "create:attribute_filter",
            Self::PackageFilter => "create:package_filter",
            Self::CraftingBlueprint => "create:crafting_blueprint",
            Self::LinkedController => "create:linked_controller",
            Self::Toolbox => "create:toolbox",
            Self::Schedule => "create:schedule",
            Self::StockKeeperCategory => "create:stock_keeper_category",
            Self::StockKeeperRequest => "create:stock_keeper_request",
            Self::PackagePort => "create:package_port",
            Self::RedstoneRequester => "create:redstone_requester",
            Self::FactoryPanelSetItem => "create:factory_panel_set_item",
            Self::AutocannonAmmoContainer => "createbigcannons:autocannon_ammo_container",
            Self::LinkedTypewriter => "simulated:linked_typewriter",
            Self::VeinAtlas => "createoreexcavation:vein_atlas",
        }
    }

    pub(super) fn own_slots(self) -> usize {
        match self {
            Self::SchematicTable => 2,
            Self::Schematicannon => 5,
            Self::Filter => 18,
            Self::AttributeFilter => 2,
            Self::PackageFilter => 0,
            Self::CraftingBlueprint => 11,
            Self::LinkedController => 12,
            Self::Toolbox => 32,
            Self::Schedule => 2,
            Self::StockKeeperCategory => 1,
            Self::StockKeeperRequest => 0,
            Self::PackagePort => 18,
            Self::RedstoneRequester => 9,
            Self::FactoryPanelSetItem => 1,
            Self::AutocannonAmmoContainer => 2,
            Self::LinkedTypewriter => 2,
            Self::VeinAtlas => 0,
        }
    }

    pub(super) fn has_player_inv(self) -> bool {
        !matches!(self, Self::VeinAtlas)
    }

    fn player_before_own(self) -> bool {
        matches!(
            self,
            Self::Filter
                | Self::AttributeFilter
                | Self::PackageFilter
                | Self::CraftingBlueprint
                | Self::LinkedController
                | Self::Schedule
                | Self::RedstoneRequester
                | Self::FactoryPanelSetItem
                | Self::LinkedTypewriter
        )
    }

    pub(super) fn is_ghost_editor(self) -> bool {
        matches!(self, Self::CraftingBlueprint | Self::LinkedController)
    }

    fn hotbar_first(self) -> bool {
        matches!(self, Self::LinkedTypewriter)
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::SchematicTable => (214.0, 190.0),
            Self::Schematicannon => (234.0, 237.0),
            Self::Filter => (214.0, 206.0),
            Self::AttributeFilter => (284.0, 236.0),
            Self::PackageFilter => (216.0, 186.0),
            Self::CraftingBlueprint | Self::LinkedController => (179.0, 221.0),
            Self::Toolbox => (176.0, 248.0),
            Self::Schedule => (400.0, 224.0),
            Self::StockKeeperCategory => (400.0, 190.0),
            Self::StockKeeperRequest => (400.0, 200.0),
            Self::PackagePort => (214.0, 192.0),
            Self::RedstoneRequester => (400.0, 226.0),
            Self::FactoryPanelSetItem => (188.0, 196.0),
            Self::AutocannonAmmoContainer => (176.0, 188.0),
            Self::LinkedTypewriter => (246.0, 127.0),
            Self::VeinAtlas => (282.0, 182.0),
        }
    }
}

#[derive(Clone, Debug)]
struct AttributeEntry {
    label: String,
    data: Tag,
    inverted: bool,
}
#[derive(Clone, Debug)]
struct ScheduleEntry {
    instruction: Tag,
    conditions: Vec<Vec<Tag>>,
}
#[derive(Clone, Debug)]
struct StockEntry {
    name: String,
    stack: Stack,
    wire: Vec<u8>,
    amount: i32,
}
#[derive(Clone, Debug)]
struct OrderEntry {
    stack: Stack,
    wire: Vec<u8>,
    amount: i32,
}
#[derive(Clone, Debug)]
struct CategoryEntry {
    persistent: Tag,
    resolved: Option<(Stack, Vec<u8>)>,
}
#[derive(Clone, Debug)]
struct CraftOrder {
    pattern: Vec<Vec<u8>>,
    count: i32,
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    pos_raw: Option<i64>,
    pos: Option<[i32; 3]>,
    panel_slot: Option<i32>,
    blueprint_target: Option<(i32, i32)>,
    controller_stack: Option<Stack>,
    is_admin: bool,
    is_locked: bool,
    is_creative: bool,
    tracer_spacing: i32,
    vein_data: [i32; 3],
    show_hidden_veins: bool,
    stock_response_batches: usize,
    stock_item_count: usize,
    stock_response_complete: bool,
    stock: Vec<StockEntry>,
    pending_stock: Vec<StockEntry>,
    orders: Vec<OrderEntry>,
    crafts: Vec<CraftOrder>,
    craft_grid: [Option<usize>; 9],
    craft_selected: Option<usize>,
    craft_count: i32,
    offset: usize,
    search: String,
    address: String,
    focused: bool,
    address_focus: bool,
    blacklist: bool,
    respect_data: bool,
    attribute_mode: i32,
    pending_attributes: Option<Vec<u8>>,
    attributes: Vec<AttributeEntry>,
    attribute_candidates: Vec<AttributeEntry>,
    candidate_offset: usize,
    selected_offset: usize,
    schedule: Vec<ScheduleEntry>,
    schedule_cyclic: bool,
    schedule_progress: i32,
    schedule_selected: usize,
    schedule_text: String,
    schedule_condition: Option<(usize, usize)>,
    requester_amounts: [i32; 9],
    requester_partial: bool,
    block_settings_loaded: bool,
    cannon_replace: i32,
    cannon_skip_missing: bool,
    cannon_replace_entities: bool,
    categories: Vec<CategoryEntry>,
    category_selected: usize,
    category_name: String,
    category_editing: bool,
    category_dirty: bool,
    category_apply: bool,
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
        let mut pos_raw = None;
        let mut pos = None;
        let mut panel_slot = None;
        let mut blueprint_target = None;
        let mut controller_stack = None;
        let mut is_admin = false;
        let mut is_locked = false;
        let mut is_creative = false;
        let mut tracer_spacing = 1;
        let mut held_stack = None;
        let mut block_tag = None;

        match variant {
            Variant::SchematicTable | Variant::Schematicannon | Variant::Toolbox => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    let reads_snapshot =
                        matches!(variant, Variant::SchematicTable | Variant::Toolbox);
                    if reads_snapshot || r.remaining() > 0 {
                        let tag = r.nbt()?;
                        if reads_snapshot && !matches!(tag, Tag::Compound(_)) {
                            return Err(Error::new("expected BlockEntity menu snapshot compound"));
                        }
                        block_tag = Some(tag);
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlockEntity menu extra data"));
                    }
                }
            }
            Variant::LinkedTypewriter => {
                let raw = r.i64()?;
                pos_raw = Some(raw);
                pos = Some(unpack_block_pos(raw));
                let snapshot = r.nbt()?;
                if !matches!(snapshot, Tag::Compound(_)) {
                    return Err(Error::new("expected linked typewriter snapshot compound"));
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing linked typewriter extra data"));
                }
            }
            Variant::StockKeeperCategory | Variant::PackagePort | Variant::RedstoneRequester => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlockPos extra menu data"));
                    }
                }
            }
            Variant::Filter
            | Variant::AttributeFilter
            | Variant::PackageFilter
            | Variant::Schedule => {
                if !extra.is_empty() {
                    held_stack = decode_slot_767(&mut r)?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing HeldItemGhostItemMenu extra data"));
                    }
                }
            }
            Variant::CraftingBlueprint => {
                blueprint_target = Some((r.varint()?, r.varint()?));
                if r.remaining() != 0 {
                    return Err(Error::new("trailing BlueprintMenu extra data"));
                }
            }
            Variant::LinkedController => {
                controller_stack = Some(
                    decode_slot_767(&mut r)?
                        .ok_or_else(|| Error::new("empty LinkedControllerMenu holder"))?,
                );
                if r.remaining() != 0 {
                    return Err(Error::new("trailing LinkedControllerMenu extra data"));
                }
            }
            Variant::StockKeeperRequest => {
                if !extra.is_empty() {
                    is_admin = r.bool()?;
                    is_locked = r.bool()?;
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing StockKeeperRequestMenu extra data"));
                    }
                }
            }
            Variant::FactoryPanelSetItem => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    panel_slot = Some(r.varint()?);
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing FactoryPanelPosition extra data"));
                    }
                }
            }
            Variant::AutocannonAmmoContainer => {
                is_creative = r.bool()?;
                tracer_spacing = r.varint()?.clamp(MIN_TRACER_SPACING, MAX_TRACER_SPACING);
                if r.bool()? {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                } else if decode_slot_767(&mut r)?.is_none() {
                    return Err(Error::new("empty item-backed AutocannonAmmoContainer"));
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing AutocannonAmmoContainer extra data"));
                }
            }
            Variant::VeinAtlas => {
                if !extra.is_empty() {
                    return Err(Error::new("unexpected extra bytes on vein_atlas"));
                }
            }
        }

        let mut state = Self {
            variant,
            pos_raw,
            pos,
            panel_slot,
            blueprint_target,
            controller_stack,
            is_admin,
            is_locked,
            is_creative,
            tracer_spacing,
            vein_data: [0; 3],
            show_hidden_veins: false,
            stock_response_batches: 0,
            stock_item_count: 0,
            stock_response_complete: false,
            stock: Vec::new(),
            pending_stock: Vec::new(),
            orders: Vec::new(),
            crafts: Vec::new(),
            craft_grid: [None; 9],
            craft_selected: None,
            craft_count: 1,
            offset: 0,
            search: String::new(),
            address: String::new(),
            focused: false,
            address_focus: false,
            blacklist: false,
            respect_data: false,
            attribute_mode: 0,
            pending_attributes: None,
            attributes: Vec::new(),
            attribute_candidates: Vec::new(),
            candidate_offset: 0,
            selected_offset: 0,
            schedule: Vec::new(),
            schedule_cyclic: true,
            schedule_progress: 0,
            schedule_selected: 0,
            schedule_text: String::new(),
            schedule_condition: None,
            requester_amounts: [1; 9],
            requester_partial: false,
            block_settings_loaded: false,
            cannon_replace: 0,
            cannon_skip_missing: false,
            cannon_replace_entities: false,
            categories: Vec::new(),
            category_selected: 0,
            category_name: String::new(),
            category_editing: false,
            category_dirty: false,
            category_apply: false,
        };
        if let Some(stack) = held_stack {
            if variant == Variant::AttributeFilter
                && let Some(patch) = stack.wire.0.as_deref().and_then(WirePatch::original_767)
            {
                state.pending_attributes =
                    component_bytes_767(&patch, "create:attribute_filter_matched_attributes")?;
            }
            for (id, value) in stack.added {
                if let Component::Nbt(tag) = value {
                    match id {
                        component::CREATE_TRAIN_SCHEDULE => state.read_schedule(&tag)?,
                        component::CREATE_ATTRIBUTE_MODE => {
                            if let Tag::Int(mode) = tag {
                                state.attribute_mode = mode;
                            }
                        }
                        component::CREATE_FILTER_RESPECT_NBT => {
                            state.respect_data = matches!(tag,Tag::Byte(v)if v!=0)
                        }
                        component::CREATE_FILTER_BLACKLIST => {
                            state.blacklist = matches!(tag,Tag::Byte(v)if v!=0)
                        }
                        component::CREATE_PACKAGE_ADDRESS => {
                            if let Tag::String(value) = tag {
                                state.address = value.to_string_lossy();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(tag) = block_tag {
            state.sync_block_entity(&tag);
        }
        Ok(state)
    }

    pub(super) fn slot_count(&self) -> usize {
        self.variant.own_slots()
    }

    pub(super) fn hides_inventory(&self) -> bool {
        !self.variant.has_player_inv()
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.variant.own_slots() + if self.variant.has_player_inv() { 36 } else { 0 }
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        let own = self.variant.own_slots();
        if !self.variant.has_player_inv() {
            return (wire < own).then_some(300 + wire);
        }
        if self.variant.player_before_own() {
            if wire < 36 {
                if self.variant.hotbar_first() {
                    Some(wire)
                } else if wire < 27 {
                    Some(9 + wire)
                } else {
                    Some(wire - 27)
                }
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
                _ => None,
            }
        }
    }

    pub(super) fn blocks_controller_slot(
        &self,
        slot: usize,
        selected: usize,
        input: Input,
    ) -> bool {
        self.variant == Variant::LinkedController
            && slot == selected
            && !matches!(input, Input::Throw | Input::Clone)
    }

    pub(super) fn ghost_edit(
        &self,
        slot: usize,
        input: Input,
        carried: Option<&ItemStack>,
    ) -> Option<Option<ItemStack>> {
        if !self.variant.is_ghost_editor()
            || !(300..300 + self.slot_count()).contains(&slot)
            || matches!(input, Input::Throw | Input::Clone)
        {
            return None;
        }
        // GhostItemMenu copies the carried item with count one, including on right click.
        Some(carried.cloned().map(|mut stack| {
            stack.count = 1;
            stack
        }))
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        if let Ok(idx) = usize::try_from(index) {
            if self.variant == Variant::AutocannonAmmoContainer && idx == 0 {
                self.tracer_spacing = value.clamp(MIN_TRACER_SPACING, MAX_TRACER_SPACING);
            } else if self.variant == Variant::VeinAtlas && idx < self.vein_data.len() {
                self.vein_data[idx] = value;
            }
        }
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if (0..36).contains(&slot) && self.variant.has_player_inv() {
            let (px, my, hy): (f32, f32, f32) = match self.variant {
                Variant::SchematicTable => (38.0, 107.0, 165.0),
                Variant::Schematicannon => (37.0, 161.0, 219.0),
                Variant::Filter => (38.0, 121.0, 179.0),
                Variant::AttributeFilter => (51.0, 151.0, 209.0),
                Variant::PackageFilter => (40.0, 101.0, 159.0),
                Variant::CraftingBlueprint | Variant::LinkedController => (8.0, 131.0, 189.0),
                Variant::Toolbox => (8.0, 165.0, 223.0),
                Variant::Schedule => (46.0, 140.0, 198.0),
                Variant::StockKeeperCategory => (18.0, 106.0, 164.0),
                Variant::StockKeeperRequest => (-1000.0, 0.0, 58.0),
                Variant::PackagePort => (38.0, 108.0, 166.0),
                Variant::RedstoneRequester => (5.0, 142.0, 200.0),
                Variant::FactoryPanelSetItem => (13.0, 112.0, 170.0),
                Variant::AutocannonAmmoContainer => {
                    (if self.is_creative { 18.0 } else { 8.0 }, 105.0, 163.0)
                }
                Variant::LinkedTypewriter => (38.0, 59.0, 117.0),
                Variant::VeinAtlas => return None,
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
            Variant::SchematicTable => [Some((21.0, 59.0)), Some((166.0, 59.0))][own],
            Variant::Schematicannon => [
                Some((15.0, 65.0)),
                Some((171.0, 65.0)),
                Some((134.0, 19.0)),
                Some((174.0, 19.0)),
                Some((15.0, 19.0)),
            ][own],
            Variant::Filter => Some((
                23.0 + (own % 9) as f32 * 18.0,
                25.0 + (own / 9) as f32 * 18.0,
            )),
            Variant::AttributeFilter => [Some((16.0, 27.0)), Some((16.0, 62.0))][own],
            Variant::CraftingBlueprint => match own {
                0..=8 => Some((
                    29.0 + (own % 3) as f32 * 18.0,
                    21.0 + (own / 3) as f32 * 18.0,
                )),
                9 => Some((123.0, 40.0)),
                10 => Some((135.0, 57.0)),
                _ => None,
            },
            Variant::LinkedController => {
                const XS: [f32; 6] = [12.0, 36.0, 60.0, 84.0, 119.0, 143.0];
                let pair = own / 2;
                let row = own % 2;
                Some((XS[pair], 34.0 + row as f32 * 18.0))
            }
            Variant::Toolbox => {
                const XS: [f32; 8] = [79.0, 112.0, 145.0, 151.0, 145.0, 112.0, 79.0, 73.0];
                const YS: [f32; 8] = [37.0, 31.0, 37.0, 70.0, 103.0, 109.0, 103.0, 70.0];
                if own % 4 == 0 {
                    Some((XS[own / 4], YS[own / 4]))
                } else {
                    Some((-10000.0, -10000.0))
                }
            }
            Variant::Schedule => {
                if own < self.schedule_ghost_items().len() {
                    [Some((54.0, 88.0)), Some((74.0, 88.0))][own]
                } else {
                    Some((-10000.0, -10000.0))
                }
            }
            Variant::StockKeeperCategory => Some(if self.category_editing {
                (16.0, 80.0)
            } else {
                (-10000.0, -10000.0)
            }),
            Variant::PackagePort => Some((
                27.0 + (own % 9) as f32 * 18.0,
                9.0 + (own / 9) as f32 * 18.0,
            )),
            Variant::RedstoneRequester => Some((27.0 + own as f32 * 20.0, 28.0)),
            Variant::FactoryPanelSetItem => Some((74.0, 28.0)),
            Variant::AutocannonAmmoContainer => [Some((32.0, 26.0)), Some((59.0, 26.0))][own],
            Variant::LinkedTypewriter => [Some((105.0, 1.0)), Some((123.0, 1.0))][own],
            Variant::PackageFilter | Variant::StockKeeperRequest | Variant::VeinAtlas => None,
        }
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::Filter => &[
                ("clear", "Clear"),
                ("whitelist", "Allow"),
                ("blacklist", "Deny"),
                ("respect", "Match Data"),
                ("ignore", "Ignore Data"),
            ],
            Variant::AttributeFilter => &[
                ("clear", "Clear"),
                ("whitelist", "Any"),
                ("whitelist2", "All"),
                ("blacklist", "Deny"),
            ],
            Variant::PackageFilter => &[("clear", "Clear"), ("address", "Apply")],
            Variant::CraftingBlueprint | Variant::LinkedController => {
                &[("clear", "Clear"), ("confirm", "OK")]
            }
            Variant::FactoryPanelSetItem => &[("confirm", "OK")],
            Variant::RedstoneRequester => &[
                ("clear", "Clear"),
                ("partial", "Partial"),
                ("requester_save", "Apply"),
            ],
            Variant::Schematicannon => &[
                ("replace_none", "Keep blocks"),
                ("replace_solid", "Replace solid"),
                ("replace_any", "Replace all"),
                ("replace_empty", "Replace air"),
                ("skip_missing", "Skip missing"),
                ("replace_entities", "Block entities"),
                ("play", "Start"),
                ("pause", "Pause"),
                ("stop", "Stop"),
            ],
            Variant::Schedule => &[
                ("schedule_add", "Add stop"),
                ("schedule_remove", "Remove"),
                ("schedule_up", "Move up"),
                ("schedule_down", "Move down"),
                ("schedule_cyclic", "Repeat"),
                ("schedule_save", "Save"),
            ],
            Variant::Toolbox => &[("dispose", "Deposit All")],
            Variant::StockKeeperCategory => &[
                ("category_new", "New category"),
                ("category_edit", "Rename/filter"),
                ("category_up", "Move up"),
                ("category_down", "Move down"),
                ("category_remove", "Refund/delete"),
                ("category_save", "Apply"),
            ],
            Variant::StockKeeperRequest => &[
                ("refresh", "Refresh"),
                ("lock", "Lock"),
                ("order", "Order"),
                ("encode", "Requester"),
                ("previous", "Previous"),
                ("next", "Next"),
            ],
            Variant::AutocannonAmmoContainer => &[("spacing_dec", "-"), ("spacing_inc", "+")],
            Variant::VeinAtlas if self.show_hidden_veins => &[("toggle", "-")],
            Variant::VeinAtlas => &[("toggle", "+")],
            Variant::LinkedTypewriter => &[("disconnect", "Disconnect")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        if self.variant == Variant::VeinAtlas {
            return [118.0, 9.0, 16.0, 16.0];
        }
        if self.variant == Variant::Toolbox {
            return [111.0, 69.0, 18.0, 18.0];
        }
        if self.variant == Variant::FactoryPanelSetItem {
            return [148.0, 69.0, 18.0, 18.0];
        }
        if self.variant.is_ghost_editor() {
            return [if idx == 0 { 117.0 } else { 146.0 }, 85.0, 18.0, 18.0];
        }
        if self.variant == Variant::StockKeeperRequest {
            return [150.0, 18.0 + idx as f32 * 18.0, 68.0, 15.0];
        }
        if self.variant == Variant::Schedule {
            return [138.0, 18.0 + idx as f32 * 18.0, 68.0, 15.0];
        }
        if self.variant == Variant::Schematicannon {
            return [
                14.0 + (idx % 3) as f32 * 70.0,
                86.0 + (idx / 3) as f32 * 18.0,
                68.0,
                15.0,
            ];
        }
        if matches!(
            self.variant,
            Variant::RedstoneRequester | Variant::StockKeeperCategory
        ) {
            return [220.0, 18.0 + idx as f32 * 18.0, 164.0, 15.0];
        }
        let (w, _) = self.variant.size();
        [w - 76.0, 18.0 + idx as f32 * 18.0, 68.0, 15.0]
    }

    pub(super) fn confirm_at(&self, point: (f32, f32), button: u8) -> bool {
        if button != 0 {
            return false;
        }
        match self.variant {
            Variant::FactoryPanelSetItem => contains(self.button_rect(0), point),
            Variant::CraftingBlueprint | Variant::LinkedController => {
                contains(self.button_rect(1), point)
            }
            _ => false,
        }
    }

    fn button_enabled(&self, action: &str) -> bool {
        match action {
            "lock" => self.is_admin,
            "partial" | "requester_save" | "skip_missing" | "replace_entities" => {
                self.block_settings_loaded
            }
            "dispose" => self.pos_raw.is_some(),
            "whitelist" if self.variant == Variant::AttributeFilter => self.attribute_mode != 0,
            "whitelist2" if self.variant == Variant::AttributeFilter => self.attribute_mode != 1,
            "blacklist" if self.variant == Variant::AttributeFilter => self.attribute_mode != 2,
            _ => true,
        }
    }

    fn attribute_candidate_enabled(&self, candidate: &AttributeEntry) -> bool {
        self.pending_attributes.is_none()
            && self.attributes.len() < 4096
            && !self
                .attributes
                .iter()
                .any(|entry| entry.data == candidate.data)
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if self.confirm_at(point, button) {
            return Click::Consumed;
        }
        if self.variant == Variant::StockKeeperCategory && button == 0 {
            if self.category_editing && contains([40.0, 80.0, 160.0, 16.0], point) {
                self.focused = true;
                return Click::Consumed;
            }
            if contains([8.0, 20.0, 190.0, 54.0], point) {
                self.commit_category_name();
                self.category_selected = (self.offset + ((point.1 - 20.0) / 18.0) as usize)
                    .min(self.categories.len().saturating_sub(1));
                self.category_editing = false;
                return Click::Consumed;
            }
        }
        if self.variant == Variant::Schedule
            && let Some(click) = self.schedule_editor_click(point, button)
        {
            return click;
        }
        if self.variant == Variant::AttributeFilter && contains([40.0, 18.0, 160.0, 72.0], point) {
            let index = self.candidate_offset + ((point.1 - 18.0) / 18.0) as usize;
            if let Some(candidate) = self.attribute_candidates.get(index).cloned()
                && button <= 1
                && self.attribute_candidate_enabled(&candidate)
            {
                let inverted = button == 1;
                let mut w = Writer::new();
                w.varint(if inverted { 7 } else { 6 });
                w.bool(true);
                w.nbt(&Tag::compound([("attribute", candidate.data.clone())]));
                self.attributes.push(AttributeEntry {
                    inverted,
                    ..candidate
                });
                return Click::Send("create:configure_filter", w.data);
            }
            return Click::Consumed;
        }
        if self.variant == Variant::Schedule && button == 0 {
            if contains([8.0, 112.0, 124.0, 16.0], point) {
                self.focused = true;
                return Click::Consumed;
            }
            if contains([8.0, 20.0, 124.0, 54.0], point) {
                let index = self.offset + ((point.1 - 20.0) / 18.0) as usize;
                if index < self.schedule.len() {
                    self.commit_schedule_text();
                    self.schedule_selected = index;
                    self.schedule_condition = None;
                    self.load_schedule_text();
                }
                return Click::Consumed;
            }
        }
        if self.variant == Variant::StockKeeperRequest {
            if button <= 1 && contains([238.0, 38.0, 54.0, 54.0], point) {
                let cell =
                    ((point.1 - 38.0) / 18.0) as usize * 3 + ((point.0 - 238.0) / 18.0) as usize;
                if button == 1 {
                    self.craft_grid[cell] = None;
                }
                self.craft_selected = Some(cell);
                return Click::Consumed;
            }
            if button == 0 && contains([228.0, 118.0, 164.0, 17.0], point) {
                let ingredients = std::array::from_fn(|i| self.craft_grid[i].into_iter().collect());
                if self.add_crafting_order(&ingredients, self.craft_count) {
                    self.craft_selected = None;
                }
                return Click::Consumed;
            }
            if button == 0 && contains([228.0, 140.0, 164.0, 17.0], point) {
                self.craft_grid = [None; 9];
                self.craft_selected = None;
                return Click::Consumed;
            }
            if button == 0 && contains([228.0, 162.0, 164.0, 17.0], point) {
                self.crafts.clear();
                self.orders.clear();
                return Click::Consumed;
            }
            if contains([8.0, 24.0, 132.0, 15.0], point) {
                self.focused = true;
                self.address_focus = false;
                return Click::Consumed;
            }
            if contains([8.0, 154.0, 132.0, 15.0], point) {
                self.focused = true;
                self.address_focus = true;
                return Click::Consumed;
            }
            self.focused = false;
            if contains([8.0, 44.0, 132.0, 100.0], point) && button <= 1 {
                let index = self.offset + ((point.1 - 44.0) / 20.0) as usize;
                if let Some(entry) = self.matching_stock().get(index).copied() {
                    if let Some(cell) = self.craft_selected {
                        let selected = self.stock.iter().position(|e| std::ptr::eq(e, entry));
                        self.craft_grid[cell] = if button == 0 { selected } else { None };
                        return Click::Consumed;
                    }
                    let (wire, stack, available) =
                        (entry.wire.clone(), entry.stack.clone(), entry.amount);
                    if let Some(order) = self.orders.iter_mut().find(|o| o.wire == wire) {
                        order.amount = if button == 0 {
                            order.amount.saturating_add(1).min(available)
                        } else {
                            order.amount.saturating_sub(1)
                        };
                    } else if button == 0 && available > 0 {
                        self.orders.push(OrderEntry {
                            stack,
                            wire,
                            amount: 1,
                        });
                    }
                    self.orders.retain(|o| o.amount > 0);
                }
                return Click::Consumed;
            }
        } else if matches!(
            self.variant,
            Variant::PackageFilter | Variant::RedstoneRequester
        ) && contains([8.0, 70.0, 132.0, 15.0], point)
        {
            self.focused = true;
            self.address_focus = true;
            return Click::Consumed;
        }
        if button != 0 {
            return Click::Ignored;
        }
        for (idx, &(action, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                if !self.button_enabled(action) {
                    return Click::Consumed;
                }
                return match action {
                    "category_new" => {
                        if !self.block_settings_loaded || self.categories.len() >= 4096 {
                            return Click::Consumed;
                        }
                        self.commit_category_name();
                        self.categories.push(CategoryEntry {
                            persistent: Tag::Compound(Default::default()),
                            resolved: None,
                        });
                        self.category_selected = self.categories.len() - 1;
                        self.offset = self.category_selected.saturating_sub(2);
                        self.category_name.clear();
                        self.category_editing = true;
                        self.category_dirty = true;
                        Click::Consumed
                    }
                    "category_edit" => {
                        if let Some(entry) = self.categories.get(self.category_selected) {
                            self.category_name = category_name(&entry.persistent);
                            self.category_editing = true;
                        }
                        Click::Consumed
                    }
                    "category_up" | "category_down" => {
                        self.commit_category_name();
                        let from = self.category_selected;
                        let to = if action == "category_up" {
                            from.saturating_sub(1)
                        } else {
                            (from + 1).min(self.categories.len().saturating_sub(1))
                        };
                        if from < self.categories.len() {
                            self.categories.swap(from, to);
                            self.category_selected = to;
                            self.category_dirty = true;
                        }
                        Click::Consumed
                    }
                    "category_remove" => {
                        let Some(entry) = self.categories.get(self.category_selected) else {
                            return Click::Consumed;
                        };
                        let Some(pos) = self.pos_raw else {
                            return Click::Consumed;
                        };
                        let mut w = Writer::new();
                        w.i64(pos);
                        if let Some((_, wire)) = &entry.resolved {
                            w.bytes(wire);
                        } else if entry.persistent.get("id").is_some() {
                            return Click::Consumed;
                        }
                        let refund = entry.resolved.is_some();
                        self.categories.remove(self.category_selected);
                        self.category_selected = self
                            .category_selected
                            .min(self.categories.len().saturating_sub(1));
                        self.category_dirty = true;
                        self.category_editing = false;
                        if refund {
                            Click::Send("create:refund_stock_keeper_category", w.data)
                        } else {
                            Click::Consumed
                        }
                    }
                    "category_save" => {
                        self.commit_category_name();
                        self.category_apply = true;
                        Click::Consumed
                    }
                    "schedule_add" => {
                        if self.schedule.len() >= 1024 {
                            return Click::Consumed;
                        }
                        self.commit_schedule_text();
                        self.schedule.push(ScheduleEntry {
                            instruction: Tag::compound([
                                ("Id", Tag::String("create:destination".into())),
                                ("Data", Tag::compound([("Text", Tag::String("*".into()))])),
                            ]),
                            conditions: vec![vec![Tag::compound([
                                ("Id", Tag::String("create:delay".into())),
                                (
                                    "Data",
                                    Tag::compound([
                                        ("Value", Tag::Int(5)),
                                        ("TimeUnit", Tag::Int(1)),
                                    ]),
                                ),
                            ])]],
                        });
                        self.schedule_selected = self.schedule.len() - 1;
                        self.schedule_condition = None;
                        self.offset = self.schedule_selected.saturating_sub(2);
                        self.load_schedule_text();
                        Click::Consumed
                    }
                    "schedule_remove" => {
                        if self.schedule_selected < self.schedule.len() {
                            self.schedule.remove(self.schedule_selected);
                            self.schedule_condition = None;
                            self.schedule_selected = self
                                .schedule_selected
                                .min(self.schedule.len().saturating_sub(1));
                            self.load_schedule_text();
                        }
                        Click::Consumed
                    }
                    "schedule_up" | "schedule_down" => {
                        self.commit_schedule_text();
                        let from = self.schedule_selected;
                        let to = if action == "schedule_up" {
                            from.saturating_sub(1)
                        } else {
                            (from + 1).min(self.schedule.len().saturating_sub(1))
                        };
                        if from < self.schedule.len() {
                            self.schedule.swap(from, to);
                            self.schedule_selected = to;
                        }
                        Click::Consumed
                    }
                    "schedule_cyclic" => {
                        self.schedule_cyclic = !self.schedule_cyclic;
                        Click::Consumed
                    }
                    "schedule_save" => {
                        self.commit_schedule_text();
                        self.schedule_packet()
                    }
                    "whitelist" | "whitelist2" | "blacklist" | "respect" | "ignore" => {
                        let option = match action {
                            "whitelist" => 0,
                            "whitelist2" => 1,
                            "blacklist" => 2,
                            "respect" => 3,
                            _ => 4,
                        };
                        if option <= 2 {
                            self.blacklist = option == 2;
                        }
                        if option == 3 || option == 4 {
                            self.respect_data = option == 3;
                        }
                        self.attribute_mode = option;
                        let mut w = Writer::new();
                        w.varint(option);
                        w.bool(false);
                        Click::Send("create:configure_filter", w.data)
                    }
                    "address" => self.address_packet(),
                    "partial" => {
                        self.requester_partial = !self.requester_partial;
                        Click::Consumed
                    }
                    "requester_save" => self.requester_packet(),
                    "replace_none" | "replace_solid" | "replace_any" | "replace_empty"
                    | "skip_missing" | "replace_entities" | "play" | "pause" | "stop" => {
                        let option = match action {
                            "replace_none" => 0,
                            "replace_solid" => 1,
                            "replace_any" => 2,
                            "replace_empty" => 3,
                            "skip_missing" => 4,
                            "replace_entities" => 5,
                            "play" => 6,
                            "pause" => 7,
                            _ => 8,
                        };
                        let set = if option == 4 {
                            self.cannon_skip_missing = !self.cannon_skip_missing;
                            self.cannon_skip_missing
                        } else if option == 5 {
                            self.cannon_replace_entities = !self.cannon_replace_entities;
                            self.cannon_replace_entities
                        } else {
                            if option < 4 {
                                self.cannon_replace = option;
                            }
                            true
                        };
                        let mut w = Writer::new();
                        w.varint(option);
                        w.bool(set);
                        Click::Send("create:configure_schematicannon", w.data)
                    }
                    "order" | "encode" => self.order_packet(action == "encode"),
                    "previous" | "next" => {
                        let max = self.matching_stock().len().saturating_sub(5);
                        self.offset = if action == "next" {
                            (self.offset + 5).min(max)
                        } else {
                            self.offset.saturating_sub(5)
                        };
                        Click::Consumed
                    }
                    "clear" => {
                        if self.variant == Variant::PackageFilter {
                            self.address.clear();
                        }
                        if self.variant == Variant::AttributeFilter {
                            self.attributes.clear();
                            self.pending_attributes = None;
                            self.selected_offset = 0;
                        }
                        Click::Send(CLEAR_CONTAINER_CHANNEL, Vec::new())
                    }
                    "dispose" => {
                        let Some(raw) = self.pos_raw else {
                            return Click::Consumed;
                        };
                        let mut w = Writer::new();
                        w.i64(raw);
                        Click::Send(TOOLBOX_DISPOSE_ALL_CHANNEL, w.data)
                    }
                    "refresh" => {
                        let Some(raw) = self.pos_raw else {
                            return Click::Consumed;
                        };
                        let mut w = Writer::new();
                        w.i64(raw);
                        Click::Send(LOGISTICS_STOCK_REQUEST_CHANNEL, w.data)
                    }
                    "lock" => {
                        let Some(raw) = self.pos_raw else {
                            return Click::Consumed;
                        };
                        self.is_locked = !self.is_locked;
                        let mut w = Writer::new();
                        w.i64(raw);
                        w.bool(self.is_locked);
                        Click::Send(LOCK_STOCK_KEEPER_CHANNEL, w.data)
                    }
                    "spacing_dec" | "spacing_inc" => {
                        let next = if action == "spacing_inc" {
                            (self.tracer_spacing + 1).min(MAX_TRACER_SPACING)
                        } else {
                            (self.tracer_spacing - 1).max(MIN_TRACER_SPACING)
                        };
                        if next == self.tracer_spacing {
                            return Click::Consumed;
                        }
                        self.tracer_spacing = next;
                        let mut w = Writer::new();
                        w.varint(7);
                        w.varint(next);
                        Click::Send(CBC_NEOFORGE_CHANNEL, w.data)
                    }
                    "toggle" => {
                        // With no selected discovery, the Java toggle only changes the local view.
                        self.show_hidden_veins = !self.show_hidden_veins;
                        Click::Consumed
                    }
                    "disconnect" => {
                        let Some(raw) = self.pos_raw else {
                            return Click::Consumed;
                        };
                        let mut w = Writer::new();
                        w.i64(raw);
                        Click::Send(TYPEWRITER_DISCONNECT_CHANNEL, w.data)
                    }
                    _ => Click::Consumed,
                };
            }
        }
        Click::Ignored
    }

    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            LOGISTICS_STOCK_RESPONSE_CHANNEL => {
                let last = r.bool()?;
                let pos_raw = r.i64()?;
                if self.variant != Variant::StockKeeperRequest || self.pos_raw != Some(pos_raw) {
                    return Ok(false);
                }
                let count = r.count(16384)?;
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let start = r.position();
                    let stack = decode_slot_767(&mut r)?;
                    let wire = r.since(start).to_vec();
                    let amount = r.varint()?;
                    if amount < 0 {
                        return Err(Error::new("negative stock amount"));
                    }
                    if let Some(stack) = stack {
                        entries.push(StockEntry {
                            name: format!("Item {}", stack.item),
                            stack,
                            wire,
                            amount,
                        });
                    }
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing logistics_stock_response bytes"));
                }
                if self.stock_response_complete {
                    self.stock_response_batches = 0;
                    self.stock_item_count = 0;
                    self.pending_stock.clear();
                }
                if self.pending_stock.len().saturating_add(entries.len()) > 65536 {
                    return Err(Error::new("stock response exceeds capacity"));
                }
                self.pending_stock.extend(entries);
                if last {
                    self.stock = std::mem::take(&mut self.pending_stock);
                    self.craft_grid = [None; 9];
                    self.craft_selected = None;
                    self.offset = self
                        .offset
                        .min(self.matching_stock().len().saturating_sub(5));
                }
                self.stock_response_batches += 1;
                self.stock_item_count += count;
                self.stock_response_complete = last;
                Ok(true)
            }
            REDSTONE_REQUESTER_EFFECT_CHANNEL => {
                let _pos = unpack_block_pos(r.i64()?);
                let _success = r.bool()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing redstone_requester_effect bytes"));
                }
                Ok(true)
            }
            VEINS_INFO_CHANNEL => {
                let _ = r.rest();
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn attribute_reference_slot(&self) -> Option<usize> {
        (self.variant == Variant::AttributeFilter).then_some(300)
    }

    pub(super) fn resolve_categories(
        &mut self,
        mut resolve: impl FnMut(&Tag) -> Option<(Stack, Vec<u8>)>,
    ) {
        for entry in &mut self.categories {
            if entry.resolved.is_none() && entry.persistent.get("id").is_some() {
                entry.resolved = resolve(&entry.persistent);
            }
        }
    }

    pub(super) fn set_category_stack(
        &mut self,
        persistent: Tag,
        stack: Option<(Stack, Vec<u8>)>,
    ) -> bool {
        if self.variant != Variant::StockKeeperCategory || !self.category_editing {
            return false;
        }
        let Some(entry) = self.categories.get_mut(self.category_selected) else {
            return false;
        };
        if !matches!(persistent, Tag::Compound(_)) {
            return false;
        }
        entry.persistent = persistent;
        entry.resolved = stack;
        self.category_dirty = true;
        true
    }

    fn commit_category_name(&mut self) {
        if !self.category_editing {
            return;
        }
        if let Some(entry) = self.categories.get_mut(self.category_selected)
            && let Tag::Compound(persistent) = &mut entry.persistent
            && persistent.contains_key(&JavaString::from("id"))
        {
            let components = persistent
                .entry("components".into())
                .or_insert_with(|| Tag::Compound(Default::default()));
            if let Tag::Compound(components) = components {
                let previous = components.get(&JavaString::from("minecraft:custom_name"));
                let desired = if self.category_name.trim().is_empty() {
                    None
                } else {
                    Some(Tag::String(self.category_name.as_str().into()))
                };
                if previous == desired.as_ref() {
                    return;
                }
                if self.category_name.trim().is_empty() {
                    components.remove(&JavaString::from("minecraft:custom_name"));
                } else {
                    components.insert(
                        "minecraft:custom_name".into(),
                        Tag::String(self.category_name.as_str().into()),
                    );
                }
                entry.resolved = None;
                self.category_dirty = true;
            }
        }
    }

    fn category_packet(&self) -> Click {
        let Some(pos) = self.pos_raw.filter(|_| self.block_settings_loaded) else {
            return Click::Consumed;
        };
        if self
            .categories
            .iter()
            .any(|entry| entry.persistent.get("id").is_some() && entry.resolved.is_none())
        {
            return Click::Consumed;
        }
        let mut w = Writer::new();
        w.i64(pos);
        w.varint(self.categories.len() as i32);
        for entry in &self.categories {
            if let Some((_, wire)) = &entry.resolved {
                w.bytes(wire);
            } else {
                w.varint(0);
            }
        }
        Click::Send("create:configure_stock_keeper_categories", w.data)
    }

    pub(super) fn flush_categories(
        &mut self,
        resolve: impl FnMut(&Tag) -> Option<(Stack, Vec<u8>)>,
    ) -> Click {
        self.commit_category_name();
        self.resolve_categories(resolve);
        let click = self.category_packet();
        if matches!(click, Click::Send(..)) {
            self.category_dirty = false;
        }
        click
    }

    pub(super) fn take_category_apply(&mut self) -> bool {
        std::mem::take(&mut self.category_apply)
    }

    /// Sends the categories on menu close only when something was edited.
    pub(super) fn close_categories(
        &mut self,
        resolve: impl FnMut(&Tag) -> Option<(Stack, Vec<u8>)>,
    ) -> Click {
        self.commit_category_name();
        if !self.category_dirty {
            return Click::Ignored;
        }
        self.flush_categories(resolve)
    }

    pub(super) fn schedule_ghost_items(&self) -> Vec<Option<&Tag>> {
        let Some(data) = self.schedule_target().and_then(|t| t.get("Data")) else {
            return Vec::new();
        };
        match self.schedule_target().map(schedule_kind).as_deref() {
            Some("create:item_threshold") => vec![data.get("Item")],
            Some("create:fluid_threshold") => vec![data.get("Bucket")],
            Some("create:redstone_link") => match data.get("Frequency") {
                Some(Tag::List(items)) => vec![items.first(), items.get(1)],
                _ => vec![None, None],
            },
            _ => Vec::new(),
        }
    }

    // Only an explicit user ghost edit reaches this method; server slot hydration
    // never replaces retained schedule data with an initially empty proxy slot.
    pub(super) fn edit_schedule_ghost(&mut self, slot: usize, persistent: Tag) -> bool {
        if self.variant != Variant::Schedule || !matches!(persistent, Tag::Compound(_)) {
            return false;
        }
        let kind = self
            .schedule_target()
            .map(schedule_kind)
            .unwrap_or_default();
        let Some(Tag::Compound(data)) = self.schedule_target_mut().and_then(|t| t.get_mut("Data"))
        else {
            return false;
        };
        match kind.as_str() {
            "create:item_threshold" | "create:fluid_threshold" if slot == 0 => {
                data.insert(
                    if kind == "create:item_threshold" {
                        "Item"
                    } else {
                        "Bucket"
                    }
                    .into(),
                    persistent,
                );
            }
            "create:redstone_link" if slot < 2 => {
                let frequency = data
                    .entry("Frequency".into())
                    .or_insert_with(|| Tag::List(vec![Tag::Compound(Default::default()); 2]));
                let Tag::List(items) = frequency else {
                    return false;
                };
                if items.len() != 2 {
                    return false;
                }
                items[slot] = persistent;
            }
            _ => return false,
        }
        true
    }

    pub(super) fn resolve_attributes(
        &mut self,
        mut lookup: impl FnMut(&str, i32) -> Option<String>,
    ) -> Result<()> {
        let Some(bytes) = self.pending_attributes.as_ref() else {
            return Ok(());
        };
        let mut r = Reader::new(bytes);
        let count = r.count(4096)?;
        let mut attributes = Vec::with_capacity(count);
        for _ in 0..count {
            let kind = r.varint()?;
            let kind = lookup("create:item_attribute_type", kind)
                .ok_or_else(|| Error::new("unknown Create item attribute type"))?;
            let value = match kind.as_str() {
                "create:added_by" | "create:has_name" | "create:book_author" | "create:in_tag" => {
                    Tag::String(r.string(32767)?.as_str().into())
                }
                "create:book_copy" => {
                    let generation = r.i32()?;
                    if generation < 0 {
                        return Err(Error::new("negative book generation"));
                    }
                    Tag::Int(generation)
                }
                "create:shulker_fill_level" => {
                    let level = r.varint()?;
                    let name = ["empty", "partial", "full"]
                        .get(level as usize)
                        .ok_or_else(|| Error::new("invalid shulker level"))?;
                    Tag::String((*name).into())
                }
                "create:has_color" => {
                    let index = r.varint()?;
                    let name = DYE_COLORS
                        .get(index as usize)
                        .ok_or_else(|| Error::new("invalid dye color"))?;
                    Tag::String((*name).into())
                }
                "create:in_item_group" => {
                    if !r.bool()? {
                        return Err(Error::new("null creative tab attribute"));
                    }
                    Tag::String(r.string(32767)?.as_str().into())
                }
                "create:has_fluid" => {
                    if !r.bool()? {
                        return Err(Error::new("null fluid attribute"));
                    }
                    let id = r.varint()?;
                    let name = lookup("minecraft:fluid", id)
                        .ok_or_else(|| Error::new("unknown fluid attribute"))?;
                    Tag::String(name.as_str().into())
                }
                "create:has_enchant" => {
                    let holder = r.varint()?;
                    if holder <= 0 {
                        return Err(Error::new("direct enchantment attribute unsupported"));
                    }
                    let name = lookup("minecraft:enchantment", holder - 1)
                        .ok_or_else(|| Error::new("unknown enchantment attribute"))?;
                    Tag::String(name.as_str().into())
                }
                name if SINGLETON_ATTRIBUTES.contains(&name) => Tag::Compound(Default::default()),
                _ => return Err(Error::new(format!("unsupported Create attribute {kind}"))),
            };
            let inverted = r.bool()?;
            let data = attribute_data(&kind, value);
            let label = attribute_label(&data);
            attributes.push(AttributeEntry {
                label,
                data,
                inverted,
            });
        }
        if r.remaining() != 0 {
            return Err(Error::new("trailing Create attribute bytes"));
        }
        self.attributes = attributes;
        self.pending_attributes = None;
        self.selected_offset = self
            .selected_offset
            .min(self.attributes.len().saturating_sub(2));
        Ok(())
    }

    pub(super) fn update_attribute_candidates(
        &mut self,
        stack: Option<&Stack>,
        resource: &str,
        tags: &[String],
    ) {
        if self.variant != Variant::AttributeFilter {
            return;
        }
        let mut candidates = Vec::new();
        let mut add = |kind: &str, value: Tag| {
            let data = attribute_data(kind, value);
            let label = attribute_label(&data);
            if !candidates
                .iter()
                .any(|old: &AttributeEntry| old.data == data)
            {
                candidates.push(AttributeEntry {
                    label,
                    data,
                    inverted: false,
                });
            }
        };
        if let Some(stack) = stack {
            for tag in tags.iter().take(4096) {
                add("create:in_tag", Tag::String(tag.as_str().into()));
            }
            if stack.damage() > 0 {
                add("create:damaged", Tag::Compound(Default::default()));
            }
            if let Some(Component::Int(max)) = stack.component(component::MAX_DAMAGE)
                && *max > 0
                && i64::from(stack.damage()) * 4 > i64::from(*max) * 3
            {
                add("create:badly_damaged", Tag::Compound(Default::default()));
            }
            if stack.component(component::CUSTOM_NAME).is_some() {
                add("create:renamed", Tag::Compound(Default::default()));
            }
            if matches!(
                stack.component(component::MAX_STACK_SIZE),
                Some(Component::Int(1))
            ) {
                add("create:not_stackable", Tag::Compound(Default::default()));
            }
            if let Some(Component::Enchantments(values)) = stack.component(component::ENCHANTMENTS)
                && !values.is_empty()
            {
                add("create:enchanted", Tag::Compound(Default::default()));
            }
            let path = resource.split_once(':').map_or(resource, |(_, path)| path);
            for color in DYE_COLORS {
                if path.starts_with(&format!("{color}_")) {
                    add("create:has_color", Tag::String(color.into()));
                }
            }
            if let Some(Component::WrittenBook(book)) =
                stack.component(component::WRITTEN_BOOK_CONTENT)
            {
                if !book.author.is_empty() {
                    add(
                        "create:book_author",
                        Tag::String(book.author.as_str().into()),
                    );
                }
                add("create:book_copy", Tag::Int(book.generation));
            }
        }
        let changed = self
            .attribute_candidates
            .iter()
            .map(|c| &c.data)
            .ne(candidates.iter().map(|c| &c.data));
        self.attribute_candidates = candidates;
        if changed {
            self.candidate_offset = 0;
        }
    }

    /// Append attributes established by the real item/recipe/capability context.
    /// This accepts persistent attributes, never raw registry ordinals.
    pub(super) fn extend_attribute_candidates(
        &mut self,
        attributes: impl IntoIterator<Item = Tag>,
    ) {
        if self.variant != Variant::AttributeFilter {
            return;
        }
        for data in attributes.into_iter().take(4096) {
            let kind = match data.get("type") {
                Some(Tag::String(kind)) => kind.to_string_lossy(),
                _ => continue,
            };
            if !SINGLETON_ATTRIBUTES.contains(&kind.as_str())
                && !matches!(
                    kind.as_str(),
                    "create:in_tag"
                        | "create:in_item_group"
                        | "create:added_by"
                        | "create:has_enchant"
                        | "create:shulker_fill_level"
                        | "create:has_color"
                        | "create:has_fluid"
                        | "create:has_name"
                        | "create:book_author"
                        | "create:book_copy"
                )
            {
                continue;
            }
            if self.attribute_candidates.len() >= 4096 {
                break;
            }
            if !self
                .attribute_candidates
                .iter()
                .any(|entry| entry.data == data)
            {
                self.attribute_candidates.push(AttributeEntry {
                    label: attribute_label(&data),
                    data,
                    inverted: false,
                });
            }
        }
    }

    fn read_schedule(&mut self, tag: &Tag) -> Result<()> {
        let Some(Tag::List(entries)) = tag.get("Entries") else {
            return Err(Error::new("missing schedule entries"));
        };
        if entries.len() > 1024 {
            return Err(Error::new("schedule too large"));
        }
        let mut schedule = Vec::with_capacity(entries.len());
        for entry in entries {
            let instruction = entry
                .get("Instruction")
                .filter(|v| matches!(v, Tag::Compound(_)))
                .ok_or_else(|| Error::new("missing schedule instruction"))?
                .clone();
            let mut conditions = Vec::new();
            if let Some(Tag::List(columns)) = entry.get("Conditions") {
                if columns.len() > 256 {
                    return Err(Error::new("too many schedule alternatives"));
                }
                for column in columns {
                    let Tag::List(column) = column else {
                        return Err(Error::new("invalid schedule conditions"));
                    };
                    if column.len() > 256 || column.iter().any(|v| !matches!(v, Tag::Compound(_))) {
                        return Err(Error::new("invalid schedule condition list"));
                    }
                    conditions.push(column.clone());
                }
            }
            schedule.push(ScheduleEntry {
                instruction,
                conditions,
            });
        }
        self.schedule = schedule;
        self.schedule_selected = self
            .schedule_selected
            .min(self.schedule.len().saturating_sub(1));
        self.schedule_condition = None;
        self.schedule_cyclic = matches!(tag.get("Cyclic"),Some(Tag::Byte(v))if *v!=0);
        self.schedule_progress = if let Some(Tag::Int(v)) = tag.get("Progress") {
            *v
        } else {
            0
        };
        self.load_schedule_text();
        Ok(())
    }
    fn load_schedule_text(&mut self) {
        self.schedule_text = self
            .schedule_target()
            .and_then(|e| e.get("Data"))
            .and_then(|d| d.get(self.schedule_text_key()))
            .and_then(|t| {
                if let Tag::String(s) = t {
                    Some(s.to_string_lossy())
                } else {
                    None
                }
            })
            .unwrap_or_default();
    }
    fn commit_schedule_text(&mut self) {
        let key = self.schedule_text_key();
        if key == "Threshold" && self.schedule_text.parse::<i32>().is_err() {
            return;
        }
        let text = self.schedule_text.clone();
        if let Some(entry) = self.schedule_target_mut()
            && let Some(Tag::Compound(data)) = entry.get_mut("Data")
            && (data.contains_key(&key.into()) || key == "Threshold")
        {
            data.insert(key.into(), Tag::String(text.as_str().into()));
        }
    }

    fn schedule_target(&self) -> Option<&Tag> {
        let entry = self.schedule.get(self.schedule_selected)?;
        match self.schedule_condition {
            Some((column, row)) => entry.conditions.get(column)?.get(row),
            None => Some(&entry.instruction),
        }
    }

    fn schedule_target_mut(&mut self) -> Option<&mut Tag> {
        let entry = self.schedule.get_mut(self.schedule_selected)?;
        match self.schedule_condition {
            Some((column, row)) => entry.conditions.get_mut(column)?.get_mut(row),
            None => Some(&mut entry.instruction),
        }
    }

    fn schedule_text_key(&self) -> &'static str {
        match self.schedule_target().map(schedule_kind).as_deref() {
            Some("create:item_threshold" | "create:fluid_threshold") => "Threshold",
            _ => "Text",
        }
    }

    fn schedule_fields(&self) -> &'static [(&'static str, i32, i32, i32)] {
        match self.schedule_target().map(schedule_kind).as_deref() {
            Some("create:throttle") => &[("Value", 5, 100, 5)],
            Some("create:delay" | "create:idle") => &[("Value", 0, 120, 1), ("TimeUnit", 0, 2, 1)],
            Some("create:time_of_day") => &[
                ("Hour", 0, 23, 1),
                ("Minute", 0, 59, 1),
                ("Rotation", 0, 9, 1),
            ],
            Some("create:item_threshold") => &[("Operator", 0, 2, 1), ("Measure", 0, 1, 1)],
            Some("create:fluid_threshold") => &[("Operator", 0, 2, 1)],
            Some("create:player_count") => &[("Count", 0, 20, 1), ("Exact", 0, 1, 1)],
            Some("create:redstone_link") => &[("Inverted", 0, 1, 1)],
            _ => &[],
        }
    }

    fn schedule_editor_controls(&self) -> Vec<(&'static str, String, [f32; 4])> {
        let target = match self.schedule_condition {
            Some((column, row)) => format!("Wait {}.{} (next)", column + 1, row + 1),
            None => "Instruction (next)".into(),
        };
        let kind = self
            .schedule_target()
            .map(schedule_kind)
            .unwrap_or_default();
        let mut controls = vec![
            ("target", target, [220.0, 18.0, 172.0, 17.0]),
            (
                "type",
                kind.strip_prefix("create:")
                    .unwrap_or(&kind)
                    .replace('_', " "),
                [220.0, 38.0, 172.0, 17.0],
            ),
            ("and", "Add AND wait".into(), [220.0, 120.0, 172.0, 17.0]),
            ("or", "Add OR group".into(), [220.0, 140.0, 172.0, 17.0]),
            ("remove", "Remove wait".into(), [220.0, 160.0, 172.0, 17.0]),
        ];
        for (index, &(key, _, _, _)) in self.schedule_fields().iter().enumerate() {
            let value = self
                .schedule_target()
                .and_then(|t| t.get("Data"))
                .and_then(|d| d.get(key));
            let value = match value {
                Some(Tag::Int(v)) => *v,
                _ => 0,
            };
            let shown = match key {
                "TimeUnit" => ["ticks", "seconds", "minutes"]
                    .get(value as usize)
                    .unwrap_or(&"? ")
                    .to_string(),
                "Operator" => [">", "<", "="]
                    .get(value as usize)
                    .unwrap_or(&"?")
                    .to_string(),
                "Exact" => if value == 0 { "exactly" } else { "or above" }.into(),
                "Inverted" => if value == 0 { "powered" } else { "unpowered" }.into(),
                "Measure" => if value == 0 { "items" } else { "stacks" }.into(),
                _ => value.to_string(),
            };
            controls.push((
                key,
                format!("- {key}: {shown} +"),
                [220.0, 60.0 + index as f32 * 18.0, 172.0, 17.0],
            ));
        }
        controls
    }

    fn schedule_editor_click(&mut self, point: (f32, f32), button: u8) -> Option<Click> {
        if !contains([220.0, 18.0, 172.0, 180.0], point) {
            return None;
        }
        if button > 1 {
            return Some(Click::Consumed);
        }
        if contains([220.0, 18.0, 172.0, 17.0], point) {
            self.commit_schedule_text();
            let mut targets = vec![None];
            if let Some(entry) = self.schedule.get(self.schedule_selected) {
                for (column, conditions) in entry.conditions.iter().enumerate() {
                    for row in 0..conditions.len() {
                        targets.push(Some((column, row)));
                    }
                }
            }
            let current = targets
                .iter()
                .position(|t| *t == self.schedule_condition)
                .unwrap_or(0);
            let next = if button == 0 {
                (current + 1) % targets.len()
            } else {
                (current + targets.len() - 1) % targets.len()
            };
            self.schedule_condition = targets[next];
            self.load_schedule_text();
        } else if contains([220.0, 38.0, 172.0, 17.0], point) {
            self.commit_schedule_text();
            let types: &[&str] = if self.schedule_condition.is_some() {
                &SCHEDULE_CONDITIONS
            } else {
                &SCHEDULE_INSTRUCTIONS
            };
            let kind = self
                .schedule_target()
                .map(schedule_kind)
                .unwrap_or_default();
            let current = types.iter().position(|t| *t == kind).unwrap_or(0);
            let next = if button == 0 {
                (current + 1) % types.len()
            } else {
                (current + types.len() - 1) % types.len()
            };
            if let Some(target) = self.schedule_target_mut() {
                *target = new_schedule_target(types[next]);
            }
            self.load_schedule_text();
        } else if contains([220.0, 60.0, 172.0, 54.0], point) {
            let index = ((point.1 - 60.0) / 18.0) as usize;
            if let Some(&(key, min, max, step)) = self.schedule_fields().get(index) {
                let direction = if button == 1 || point.0 < 306.0 {
                    -1
                } else {
                    1
                };
                if let Some(Tag::Compound(data)) =
                    self.schedule_target_mut().and_then(|t| t.get_mut("Data"))
                {
                    let old = match data.get(&key.into()) {
                        Some(Tag::Int(v)) => *v,
                        _ => 0,
                    };
                    data.insert(
                        key.into(),
                        Tag::Int(old.saturating_add(step * direction).clamp(min, max)),
                    );
                }
            }
        } else if contains([220.0, 120.0, 172.0, 17.0], point) {
            self.commit_schedule_text();
            let column = self.schedule_condition.map_or(0, |t| t.0);
            if let Some(entry) = self.schedule.get_mut(self.schedule_selected) {
                if entry.conditions.is_empty() {
                    entry.conditions.push(Vec::new());
                }
                if let Some(conditions) = entry.conditions.get_mut(column)
                    && conditions.len() < 256
                {
                    conditions.push(new_schedule_target("create:delay"));
                    self.schedule_condition = Some((column, conditions.len() - 1));
                }
            }
            self.load_schedule_text();
        } else if contains([220.0, 140.0, 172.0, 17.0], point) {
            self.commit_schedule_text();
            if let Some(entry) = self.schedule.get_mut(self.schedule_selected)
                && entry.conditions.len() < 256
            {
                entry
                    .conditions
                    .push(vec![new_schedule_target("create:delay")]);
                self.schedule_condition = Some((entry.conditions.len() - 1, 0));
            }
            self.load_schedule_text();
        } else if contains([220.0, 160.0, 172.0, 17.0], point) {
            if let Some((column, row)) = self.schedule_condition
                && let Some(entry) = self.schedule.get_mut(self.schedule_selected)
                && let Some(conditions) = entry.conditions.get(column)
                && row < conditions.len()
                && (conditions.len() > 1 || entry.conditions.len() > 1)
            {
                let conditions = &mut entry.conditions[column];
                conditions.remove(row);
                if conditions.is_empty() {
                    entry.conditions.remove(column);
                }
            }
            self.schedule_condition = None;
            self.load_schedule_text();
        }
        Some(Click::Consumed)
    }

    pub(super) fn sync_block_entity(&mut self, tag: &Tag) {
        if self.focused {
            return;
        }
        match self.variant {
            Variant::StockKeeperCategory if !self.block_settings_loaded => {
                if let Some(Tag::List(entries)) = tag.get("Categories")
                    && entries.len() <= 4096
                    && entries.iter().all(|t| matches!(t, Tag::Compound(_)))
                {
                    self.categories = entries
                        .iter()
                        .map(|persistent| CategoryEntry {
                            persistent: persistent.clone(),
                            resolved: None,
                        })
                        .collect();
                    self.block_settings_loaded = true;
                }
            }
            Variant::Schematicannon => {
                let Some(options) = tag.get("Options") else {
                    return;
                };
                let Some(Tag::Int(mode)) = options.get("replace_mode") else {
                    return;
                };
                if !(0..=3).contains(mode) {
                    return;
                }
                self.cannon_replace = *mode;
                self.cannon_skip_missing =
                    matches!(options.get("skip_missing"), Some(Tag::Byte(v)) if *v != 0);
                self.cannon_replace_entities =
                    matches!(options.get("replace_block_entities"), Some(Tag::Byte(v)) if *v != 0);
                self.block_settings_loaded = true;
            }
            Variant::RedstoneRequester if !self.block_settings_loaded => {
                let Some(Tag::String(address)) = tag.get("EncodedAddress") else {
                    return;
                };
                let Some(request) = tag.get("EncodedRequest") else {
                    return;
                };
                let entries = request
                    .get("ordered_stacks")
                    .unwrap_or(request)
                    .get("entries");
                let Some(Tag::List(entries)) = entries else {
                    return;
                };
                if entries.len() > 9 {
                    return;
                }
                let mut amounts = [1; 9];
                for (index, entry) in entries.iter().enumerate() {
                    let Some(Tag::Int(count)) = entry.get("count") else {
                        return;
                    };
                    amounts[index] = (*count).max(1);
                }
                self.requester_amounts = amounts;
                self.address = address.to_string_lossy();
                self.requester_partial =
                    matches!(tag.get("AllowPartial"), Some(Tag::Byte(v)) if *v != 0);
                self.block_settings_loaded = true;
            }
            _ => {}
        }
    }

    fn requester_packet(&self) -> Click {
        let Some(pos) = self.pos_raw.filter(|_| self.block_settings_loaded) else {
            return Click::Consumed;
        };
        let mut w = Writer::new();
        w.i64(pos);
        w.string(&self.address);
        w.bool(self.requester_partial);
        w.varint(9);
        for amount in self.requester_amounts {
            w.i32(amount);
        }
        Click::Send("create:configure_redstone_requester", w.data)
    }
    fn schedule_packet(&self) -> Click {
        let mut w = Writer::new();
        w.varint(self.schedule.len() as i32);
        for entry in &self.schedule {
            w.nbt(&entry.instruction);
            w.varint(entry.conditions.len() as i32);
            for column in &entry.conditions {
                w.varint(column.len() as i32);
                for condition in column {
                    w.nbt(condition);
                }
            }
        }
        w.bool(self.schedule_cyclic);
        w.varint(self.schedule_progress);
        Click::Send("create:configure_schedule", w.data)
    }

    pub(super) fn set_item_names(&mut self, mut name: impl FnMut(&Stack) -> String) {
        for entry in self.stock.iter_mut().chain(&mut self.pending_stock) {
            entry.name = name(&entry.stack);
        }
    }

    pub(super) fn catalog_stacks(&self) -> impl Iterator<Item = &Stack> {
        self.stock.iter().map(|entry| &entry.stack)
    }

    /// Each alternative is an actual catalog index matched by a real recipe's
    /// ingredient predicate. The caller supplies the recipe's padded 3x3 grid.
    pub(super) fn add_crafting_order(&mut self, ingredients: &[Vec<usize>; 9], count: i32) -> bool {
        if self.variant != Variant::StockKeeperRequest
            || !(1..=256).contains(&count)
            || ingredients.iter().all(Vec::is_empty)
            || ingredients.iter().flatten().any(|&i| i >= self.stock.len())
        {
            return false;
        }
        let mut remaining: Vec<_> = self
            .stock
            .iter()
            .map(|entry| {
                entry.amount.saturating_sub(
                    self.orders
                        .iter()
                        .find(|o| o.wire == entry.wire)
                        .map_or(0, |o| o.amount),
                )
            })
            .collect();
        let mut additions = vec![0i32; self.stock.len()];
        let mut crafts: Vec<CraftOrder> = Vec::new();
        for _ in 0..count {
            let mut pattern = Vec::with_capacity(9);
            for alternatives in ingredients {
                if alternatives.is_empty() {
                    pattern.push(vec![0]);
                    continue;
                }
                let Some(index) = alternatives.iter().copied().find(|&i| remaining[i] > 0) else {
                    return false;
                };
                remaining[index] -= 1;
                additions[index] += 1;
                pattern.push(self.stock[index].wire.clone());
            }
            if let Some(existing) = crafts.iter_mut().find(|c| c.pattern == pattern) {
                existing.count += 1;
            } else {
                crafts.push(CraftOrder { pattern, count: 1 });
            }
        }
        if self.crafts.len().saturating_add(crafts.len()) > 4096 {
            return false;
        }
        for (entry, amount) in self.stock.iter().zip(additions) {
            if amount == 0 {
                continue;
            }
            if let Some(order) = self.orders.iter_mut().find(|o| o.wire == entry.wire) {
                order.amount += amount;
            } else {
                self.orders.push(OrderEntry {
                    stack: entry.stack.clone(),
                    wire: entry.wire.clone(),
                    amount,
                });
            }
        }
        self.crafts.extend(crafts);
        true
    }

    fn matching_stock(&self) -> Vec<&StockEntry> {
        let search = self.search.to_lowercase();
        self.stock
            .iter()
            .filter(|entry| {
                search.is_empty()
                    || entry.name.to_lowercase().contains(&search)
                    || entry.stack.item.to_string().contains(&search)
            })
            .collect()
    }

    pub(super) fn visible_items(&self) -> Vec<((f32, f32), &Stack)> {
        if self.variant == Variant::StockKeeperCategory {
            return self
                .categories
                .iter()
                .skip(self.offset)
                .take(3)
                .enumerate()
                .filter_map(|(i, e)| {
                    e.resolved
                        .as_ref()
                        .map(|(stack, _)| ((8.0, 20.0 + i as f32 * 18.0), stack))
                })
                .collect();
        }
        let mut visible: Vec<_> = self
            .matching_stock()
            .into_iter()
            .skip(self.offset)
            .take(5)
            .enumerate()
            .map(|(i, e)| ((8.0, 44.0 + i as f32 * 20.0), &e.stack))
            .collect();
        if self.variant == Variant::StockKeeperRequest {
            visible.extend(self.craft_grid.iter().enumerate().filter_map(|(i, index)| {
                index.and_then(|index| self.stock.get(index)).map(|e| {
                    (
                        (238.0 + (i % 3) as f32 * 18.0, 38.0 + (i / 3) as f32 * 18.0),
                        &e.stack,
                    )
                })
            }));
        }
        visible
    }

    fn order_packet(&self, encode: bool) -> Click {
        let Some(pos) = self.pos_raw else {
            return Click::Consumed;
        };
        if self.orders.is_empty() || self.is_locked && !self.is_admin {
            return Click::Consumed;
        }
        let mut w = Writer::new();
        w.i64(pos);
        w.varint(self.orders.len() as i32);
        for order in &self.orders {
            w.bytes(&order.wire);
            w.varint(order.amount);
        }
        let mut requirements: std::collections::BTreeMap<Vec<u8>, i64> = Default::default();
        for craft in &self.crafts {
            for wire in &craft.pattern {
                if wire != &[0] {
                    *requirements.entry(wire.clone()).or_default() += i64::from(craft.count);
                }
            }
        }
        if requirements.iter().any(|(wire, count)| {
            self.orders
                .iter()
                .find(|o| &o.wire == wire)
                .is_none_or(|o| i64::from(o.amount) < *count)
        }) {
            return Click::Consumed;
        }
        w.varint(self.crafts.len() as i32);
        for craft in &self.crafts {
            w.varint(craft.pattern.len() as i32);
            for wire in &craft.pattern {
                w.bytes(wire);
                w.varint(1);
            }
            w.varint(craft.count);
        }
        w.string(&self.address);
        w.bool(encode);
        Click::Send("create:logistics_package_request", w.data)
    }

    fn address_packet(&self) -> Click {
        let mut w = Writer::new();
        w.varint(8);
        w.bool(true);
        w.nbt(&Tag::Compound(
            [("Address".into(), Tag::String(self.address.as_str().into()))]
                .into_iter()
                .collect(),
        ));
        Click::Send("create:configure_filter", w.data)
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    pub(super) fn before_close(&mut self) -> Click {
        match self.variant {
            Variant::Schedule => {
                self.commit_schedule_text();
                self.schedule_packet()
            }
            Variant::PackageFilter => self.address_packet(),
            Variant::RedstoneRequester => self.requester_packet(),
            _ => Click::Ignored,
        }
    }
    pub(super) fn push_text(&mut self, text: &str) {
        if !self.focused {
            return;
        }
        let target = if self.variant == Variant::StockKeeperCategory {
            &mut self.category_name
        } else if self.variant == Variant::Schedule {
            &mut self.schedule_text
        } else if self.address_focus {
            &mut self.address
        } else {
            &mut self.search
        };
        let limit: usize = if self.variant == Variant::StockKeeperCategory {
            28
        } else {
            256
        };
        let remaining = limit.saturating_sub(target.chars().count());
        target.extend(text.chars().filter(|c| !c.is_control()).take(remaining));
        if !self.address_focus {
            self.offset = 0;
        }
    }
    pub(super) fn key(&mut self, key: KeyCode) -> Click {
        if !self.focused {
            return Click::Ignored;
        }
        match key {
            KeyCode::Backspace => {
                if self.variant == Variant::StockKeeperCategory {
                    self.category_name.pop();
                } else if self.variant == Variant::Schedule {
                    self.schedule_text.pop();
                } else if self.address_focus {
                    self.address.pop();
                } else {
                    self.search.pop();
                    self.offset = 0;
                }
                Click::Consumed
            }
            KeyCode::Enter => {
                self.focused = false;
                if self.variant == Variant::StockKeeperCategory {
                    self.commit_category_name();
                    Click::Consumed
                } else if self.variant == Variant::Schedule {
                    self.commit_schedule_text();
                    self.schedule_packet()
                } else if self.variant == Variant::PackageFilter {
                    self.address_packet()
                } else {
                    Click::Consumed
                }
            }
            KeyCode::Escape => {
                self.focused = false;
                Click::Consumed
            }
            _ => Click::Consumed,
        }
    }
    pub(super) fn wheel(&mut self, point: (f32, f32), delta: f32) -> bool {
        if self.variant == Variant::StockKeeperRequest
            && contains([228.0, 96.0, 164.0, 17.0], point)
        {
            self.craft_count = self
                .craft_count
                .saturating_add(delta.signum() as i32)
                .clamp(1, 256);
            return true;
        }
        if self.variant == Variant::StockKeeperCategory && contains([8.0, 20.0, 190.0, 54.0], point)
        {
            self.offset = self
                .offset
                .saturating_add_signed(-delta.signum() as isize)
                .min(self.categories.len().saturating_sub(3));
            return true;
        }
        if self.variant == Variant::RedstoneRequester
            && self.block_settings_loaded
            && contains([27.0, 28.0, 176.0, 18.0], point)
        {
            let slot = ((point.0 - 27.0) / 20.0) as usize;
            if let Some(amount) = self.requester_amounts.get_mut(slot) {
                *amount = amount.saturating_add(delta.signum() as i32).clamp(1, 256);
            }
            return true;
        }
        if self.variant == Variant::AttributeFilter {
            if contains([40.0, 18.0, 160.0, 72.0], point) {
                self.candidate_offset = self
                    .candidate_offset
                    .saturating_add_signed(-delta.signum() as isize)
                    .min(self.attribute_candidates.len().saturating_sub(4));
                return true;
            }
            if contains([40.0, 96.0, 160.0, 40.0], point) {
                self.selected_offset = self
                    .selected_offset
                    .saturating_add_signed(-delta.signum() as isize)
                    .min(self.attributes.len().saturating_sub(2));
                return true;
            }
        }
        if self.variant == Variant::Schedule && contains([8.0, 20.0, 124.0, 54.0], point) {
            self.offset = self
                .offset
                .saturating_add_signed(-delta.signum() as isize)
                .min(self.schedule.len().saturating_sub(3));
            return true;
        }
        if self.variant != Variant::StockKeeperRequest
            || !contains([8.0, 44.0, 132.0, 100.0], point)
        {
            return false;
        }
        self.offset = self
            .offset
            .saturating_add_signed(-delta.signum() as isize)
            .min(self.matching_stock().len().saturating_sub(5));
        true
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "pos": self.pos,
            "panel_slot": self.panel_slot,
            "blueprint_target": self.blueprint_target,
            "controller_item": self.controller_stack.as_ref().map(|stack| stack.item),
            "admin": self.is_admin,
            "locked": self.is_locked,
            "tracer_spacing": self.tracer_spacing,
            "vein_finite_base": (self.vein_data[1] << 16) | self.vein_data[0],
            "vein_default_infinite": self.vein_data[2] != 0,
            "stock_batches": self.stock_response_batches,
            "stock_items": self.stock_item_count,
            "catalog_items": self.stock.len(),
            "crafting_patterns": self.crafts.len(),
            "orders": self.orders.iter().map(|o|json!({"item":o.stack.item,"amount":o.amount})).collect::<Vec<_>>(),
            "address": self.address,
            "search": self.search,
            "blacklist": self.blacklist,
            "respect_data": self.respect_data,
            "settings_loaded": self.block_settings_loaded,
            "requester_amounts": self.requester_amounts,
            "requester_partial": self.requester_partial,
            "cannon_replace": self.cannon_replace,
            "cannon_skip_missing": self.cannon_skip_missing,
            "cannon_replace_entities": self.cannon_replace_entities,
            "schedule_target": self.schedule_target().map(schedule_kind),
            "schedule_condition": self.schedule_condition,
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut nodes: Vec<_> = self
            .buttons()
            .iter()
            .enumerate()
            .map(|(idx, (id, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{id}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: self.button_enabled(id),
                }
            })
            .collect();
        if self.variant == Variant::StockKeeperCategory {
            for (i, entry) in self.categories.iter().skip(self.offset).take(3).enumerate() {
                nodes.push(Node {
                    id: format!("create-category-{}", self.offset + i),
                    kind: Kind::Row,
                    label: Some(category_name(&entry.persistent)),
                    rect: [ox + 8.0, oy + 20.0 + i as f32 * 18.0, 190.0, 17.0],
                    enabled: true,
                });
            }
            if self.category_editing {
                nodes.push(Node {
                    id: "create-category-name".into(),
                    kind: Kind::Field,
                    label: Some("Category name".into()),
                    rect: [ox + 40.0, oy + 80.0, 160.0, 16.0],
                    enabled: true,
                });
            }
        }
        if self.variant == Variant::AttributeFilter {
            for (i, entry) in self
                .attribute_candidates
                .iter()
                .skip(self.candidate_offset)
                .take(4)
                .enumerate()
            {
                nodes.push(Node {
                    id: format!("create-attribute-candidate-{}", self.candidate_offset + i),
                    kind: Kind::Row,
                    label: Some(entry.label.clone()),
                    rect: [ox + 40.0, oy + 18.0 + i as f32 * 18.0, 160.0, 17.0],
                    enabled: self.attribute_candidate_enabled(entry),
                });
            }
            for (i, entry) in self
                .attributes
                .iter()
                .skip(self.selected_offset)
                .take(2)
                .enumerate()
            {
                nodes.push(Node {
                    id: format!("create-attribute-selected-{}", self.selected_offset + i),
                    kind: Kind::Row,
                    label: Some(format!(
                        "{}{}",
                        if entry.inverted { "Not " } else { "" },
                        entry.label
                    )),
                    rect: [ox + 40.0, oy + 96.0 + i as f32 * 20.0, 160.0, 19.0],
                    enabled: false,
                });
            }
        }
        if self.variant == Variant::Schedule {
            for (id, label, [x, y, w, h]) in self.schedule_editor_controls() {
                nodes.push(Node {
                    id: format!("create-schedule-editor-{id}"),
                    kind: Kind::Button,
                    label: Some(label),
                    rect: [ox + x, oy + y, w, h],
                    enabled: !self.schedule.is_empty(),
                });
            }
            for (i, entry) in self.schedule.iter().skip(self.offset).take(3).enumerate() {
                let text = entry
                    .instruction
                    .get("Data")
                    .and_then(|d| d.get("Text"))
                    .and_then(|t| {
                        if let Tag::String(s) = t {
                            Some(s.to_string_lossy())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| "Instruction".into());
                nodes.push(Node {
                    id: format!("create-schedule-{}", self.offset + i),
                    kind: Kind::Row,
                    label: Some(text),
                    rect: [ox + 8.0, oy + 20.0 + i as f32 * 18.0, 124.0, 17.0],
                    enabled: true,
                });
            }
            nodes.push(Node {
                id: "create-schedule-destination".into(),
                kind: Kind::Field,
                label: Some(self.schedule_text_key().into()),
                rect: [ox + 8.0, oy + 112.0, 124.0, 16.0],
                enabled: true,
            });
        }
        if self.variant == Variant::StockKeeperRequest {
            for i in 0..9 {
                nodes.push(Node {
                    id: format!("create-craft-cell-{i}"),
                    kind: Kind::Button,
                    label: Some(format!("Ingredient {} (right click clears)", i + 1)),
                    rect: [
                        ox + 238.0 + (i % 3) as f32 * 18.0,
                        oy + 38.0 + (i / 3) as f32 * 18.0,
                        18.0,
                        18.0,
                    ],
                    enabled: true,
                });
            }
            for (id, label, y) in [
                (
                    "count",
                    format!("Crafts: {} (scroll)", self.craft_count),
                    96.0,
                ),
                ("add", "Add crafting order".into(), 118.0),
                ("clear", "Clear pattern".into(), 140.0),
                ("reset", "Clear all orders".into(), 162.0),
            ] {
                nodes.push(Node {
                    id: format!("create-craft-{id}"),
                    kind: Kind::Button,
                    label: Some(label),
                    rect: [ox + 228.0, oy + y, 164.0, 17.0],
                    enabled: true,
                });
            }
            for (i, entry) in self
                .matching_stock()
                .into_iter()
                .skip(self.offset)
                .take(5)
                .enumerate()
            {
                let amount = self
                    .orders
                    .iter()
                    .find(|o| o.wire == entry.wire)
                    .map_or(0, |o| o.amount);
                nodes.push(Node {
                    id: format!("create-stock-{}", self.offset + i),
                    kind: Kind::Row,
                    label: Some(format!(
                        "{} stock {} order {}",
                        entry.name, entry.amount, amount
                    )),
                    rect: [ox + 8.0, oy + 44.0 + i as f32 * 20.0, 132.0, 19.0],
                    enabled: !self.is_locked || self.is_admin,
                });
            }
            nodes.push(Node {
                id: "create-stock-search".into(),
                kind: Kind::Field,
                label: Some("Search item ID".into()),
                rect: [ox + 8.0, oy + 24.0, 132.0, 15.0],
                enabled: true,
            });
        }
        if matches!(
            self.variant,
            Variant::StockKeeperRequest | Variant::PackageFilter | Variant::RedstoneRequester
        ) {
            nodes.push(Node {
                id: "create-address".into(),
                kind: Kind::Field,
                label: Some("Package address".into()),
                rect: [
                    ox + 8.0,
                    oy + if matches!(
                        self.variant,
                        Variant::PackageFilter | Variant::RedstoneRequester
                    ) {
                        70.0
                    } else {
                        154.0
                    },
                    132.0,
                    15.0,
                ],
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
        background_drawn: bool,
    ) {
        let (w, h) = self.variant.size();
        if !background_drawn {
            recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        }
        let heading = if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        if self.variant == Variant::StockKeeperCategory {
            for (i, entry) in self.categories.iter().skip(self.offset).take(3).enumerate() {
                let top = oy + 20.0 + i as f32 * 18.0;
                let start = batch.vertices.len();
                batch.text(
                    atlas,
                    &category_name(&entry.persistent),
                    ox + 28.0,
                    top + 4.0,
                    if self.offset + i == self.category_selected {
                        0xff006699
                    } else {
                        0xff202020
                    },
                    false,
                );
                batch.clip_since(start, ox + 28.0, top, ox + 198.0, top + 17.0);
            }
            if self.category_editing {
                recessed_panel(
                    batch,
                    atlas,
                    [ox + 40.0, oy + 80.0, 160.0, 16.0],
                    0xff242424,
                );
                batch.text(
                    atlas,
                    &self.category_name,
                    ox + 43.0,
                    oy + 84.0,
                    0xffffffff,
                    false,
                );
            }
        }
        if self.variant == Variant::AttributeFilter {
            for (i, entry) in self
                .attribute_candidates
                .iter()
                .skip(self.candidate_offset)
                .take(4)
                .enumerate()
            {
                let top = oy + 18.0 + i as f32 * 18.0;
                recessed_panel(batch, atlas, [ox + 40.0, top, 160.0, 17.0], 0xffaaaaaa);
                let start = batch.vertices.len();
                let color = if self.attribute_candidate_enabled(entry) {
                    0xff202020
                } else {
                    0xff666666
                };
                batch.text(atlas, &entry.label, ox + 43.0, top + 4.0, color, false);
                batch.clip_since(start, ox + 40.0, top, ox + 200.0, top + 17.0);
            }
            batch.text(
                atlas,
                "Selected (right-click: NOT)",
                ox + 40.0,
                oy + 88.0,
                0xff404040,
                false,
            );
            for (i, entry) in self
                .attributes
                .iter()
                .skip(self.selected_offset)
                .take(2)
                .enumerate()
            {
                let top = oy + 96.0 + i as f32 * 20.0;
                let label = format!(
                    "{}{}",
                    if entry.inverted { "Not " } else { "" },
                    entry.label
                );
                let start = batch.vertices.len();
                batch.text(atlas, &label, ox + 40.0, top + 4.0, 0xff202020, false);
                batch.clip_since(start, ox + 40.0, top, ox + 200.0, top + 19.0);
            }
        }
        if self.variant == Variant::AutocannonAmmoContainer {
            batch.text(
                atlas,
                &format!("Spacing {}", self.tracer_spacing),
                ox + w - 76.0,
                oy + 55.0,
                0xff202020,
                false,
            );
        }
        if self.variant == Variant::Schedule {
            for (_, label, [x, y, w, h]) in self.schedule_editor_controls() {
                recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffaaaaaa);
                let start = batch.vertices.len();
                batch.text(atlas, &label, ox + x + 3.0, oy + y + 4.0, 0xff202020, false);
                batch.clip_since(start, ox + x, oy + y, ox + x + w, oy + y + h);
            }
            for (i, entry) in self.schedule.iter().skip(self.offset).take(3).enumerate() {
                let text = entry
                    .instruction
                    .get("Data")
                    .and_then(|d| d.get("Text"))
                    .and_then(|t| {
                        if let Tag::String(s) = t {
                            Some(s.to_string_lossy())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| "Instruction".into());
                let y = oy + 20.0 + i as f32 * 18.0;
                let start = batch.vertices.len();
                batch.text(
                    atlas,
                    &text,
                    ox + 10.0,
                    y + 4.0,
                    if self.offset + i == self.schedule_selected {
                        0xff006699
                    } else {
                        0xff202020
                    },
                    false,
                );
                batch.clip_since(start, ox + 8.0, y, ox + 132.0, y + 17.0);
            }
            recessed_panel(
                batch,
                atlas,
                [ox + 8.0, oy + 112.0, 124.0, 16.0],
                0xff242424,
            );
            let start = batch.vertices.len();
            batch.text(
                atlas,
                &self.schedule_text,
                ox + 10.0,
                oy + 116.0,
                0xffffffff,
                false,
            );
            batch.clip_since(start, ox + 8.0, oy + 112.0, ox + 132.0, oy + 128.0);
            batch.text(
                atlas,
                if self.schedule_cyclic {
                    "Repeat"
                } else {
                    "Once"
                },
                ox + 8.0,
                oy + 78.0,
                0xff202020,
                false,
            );
        }
        if self.variant == Variant::StockKeeperRequest {
            batch.text(
                atlas,
                "Crafting pattern",
                ox + 228.0,
                oy + 22.0,
                0xff202020,
                false,
            );
            for i in 0..9 {
                recessed_panel(
                    batch,
                    atlas,
                    [
                        ox + 238.0 + (i % 3) as f32 * 18.0,
                        oy + 38.0 + (i / 3) as f32 * 18.0,
                        18.0,
                        18.0,
                    ],
                    if self.craft_selected == Some(i) {
                        0xff88bbdd
                    } else {
                        0xff888888
                    },
                );
            }
            for (label, y) in [
                (format!("Crafts: {} (scroll)", self.craft_count), 96.0),
                ("Add crafting order".into(), 118.0),
                ("Clear pattern".into(), 140.0),
                ("Clear all orders".into(), 162.0),
            ] {
                recessed_panel(batch, atlas, [ox + 228.0, oy + y, 164.0, 17.0], 0xffaaaaaa);
                batch.text(atlas, &label, ox + 231.0, oy + y + 4.0, 0xff202020, false);
            }
            recessed_panel(batch, atlas, [ox + 8.0, oy + 24.0, 132.0, 15.0], 0xff242424);
            batch.text(atlas, &self.search, ox + 10.0, oy + 27.0, 0xffffffff, false);
            for (i, entry) in self
                .matching_stock()
                .into_iter()
                .skip(self.offset)
                .take(5)
                .enumerate()
            {
                let top = oy + 44.0 + i as f32 * 20.0;
                let amount = self
                    .orders
                    .iter()
                    .find(|o| o.wire == entry.wire)
                    .map_or(0, |o| o.amount);
                let label = format!("{} / +{} {}", entry.amount, amount, entry.name);
                let start = batch.vertices.len();
                batch.text(atlas, &label, ox + 27.0, top + 4.0, 0xff202020, false);
                batch.clip_since(start, ox + 27.0, top, ox + 140.0, top + 19.0);
            }
        }
        if matches!(
            self.variant,
            Variant::StockKeeperRequest | Variant::PackageFilter | Variant::RedstoneRequester
        ) {
            let y = if matches!(
                self.variant,
                Variant::PackageFilter | Variant::RedstoneRequester
            ) {
                70.0
            } else {
                154.0
            };
            recessed_panel(batch, atlas, [ox + 8.0, oy + y, 132.0, 15.0], 0xff242424);
            let start = batch.vertices.len();
            batch.text(
                atlas,
                &self.address,
                ox + 10.0,
                oy + y + 3.0,
                0xffffffff,
                false,
            );
            batch.clip_since(start, ox + 10.0, oy + y, ox + 138.0, oy + y + 15.0);
        }
        if self.variant == Variant::RedstoneRequester {
            for (i, amount) in self.requester_amounts.iter().enumerate() {
                batch.text(
                    atlas,
                    &amount.to_string(),
                    ox + 27.0 + i as f32 * 20.0,
                    oy + 48.0,
                    0xff202020,
                    false,
                );
            }
            batch.text(
                atlas,
                if self.requester_partial {
                    "Partial allowed"
                } else {
                    "Whole request"
                },
                ox + 8.0,
                oy + 92.0,
                0xff202020,
                false,
            );
        }
        let point = (cursor.0 - ox, cursor.1 - oy);
        for (idx, (action, label)) in self.buttons().iter().enumerate() {
            let rect @ [x, y, bw, bh] = self.button_rect(idx);
            let enabled = self.button_enabled(action);
            let fill = if enabled && contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            let label = if *action == "dispose" { "In" } else { *label };
            let color = if enabled { 0xff202020 } else { 0xff666666 };
            let start = batch.vertices.len();
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, color, false);
            if self.variant == Variant::Schematicannon {
                batch.clip_since(start, ox + x, oy + y, ox + x + bw, oy + y + bh);
            }
        }
    }
}

fn category_name(tag: &Tag) -> String {
    if let Some(name) = tag
        .get("components")
        .and_then(|t| t.get("minecraft:custom_name"))
    {
        return horizon_client::scoreboard::comp_text(&horizon_client::scoreboard::tag_to_json(
            name,
        ))
        .resolve_legacy()
        .plain();
    }
    match tag.get("id") {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => "Empty category".into(),
    }
}

const SCHEDULE_INSTRUCTIONS: [&str; 5] = [
    "create:destination",
    "create:package_delivery",
    "create:package_retrieval",
    "create:rename",
    "create:throttle",
];
const SCHEDULE_CONDITIONS: [&str; 9] = [
    "create:delay",
    "create:time_of_day",
    "create:fluid_threshold",
    "create:item_threshold",
    "create:redstone_link",
    "create:player_count",
    "create:idle",
    "create:unloaded",
    "create:powered",
];

fn schedule_kind(tag: &Tag) -> String {
    match tag.get("Id") {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    }
}

fn new_schedule_target(kind: &str) -> Tag {
    let mut data = std::collections::BTreeMap::new();
    match kind {
        "create:destination" | "create:package_retrieval" | "create:rename" => {
            data.insert(
                "Text".into(),
                Tag::String(
                    if kind == "create:destination" {
                        "*"
                    } else {
                        ""
                    }
                    .into(),
                ),
            );
        }
        "create:throttle" => {
            data.insert("Value".into(), Tag::Int(100));
        }
        "create:delay" | "create:idle" => {
            data.insert("Value".into(), Tag::Int(5));
            data.insert("TimeUnit".into(), Tag::Int(1));
        }
        "create:time_of_day" => {
            data.insert("Hour".into(), Tag::Int(8));
            data.insert("Minute".into(), Tag::Int(0));
            data.insert("Rotation".into(), Tag::Int(5));
        }
        "create:item_threshold" | "create:fluid_threshold" => {
            data.insert("Threshold".into(), Tag::String("10".into()));
            data.insert("Operator".into(), Tag::Int(0));
            data.insert("Measure".into(), Tag::Int(0));
        }
        _ => {}
    }
    Tag::compound([
        ("Id", Tag::String(kind.into())),
        ("Data", Tag::Compound(data)),
    ])
}

const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
const SINGLETON_ATTRIBUTES: [&str; 18] = [
    "create:placeable",
    "create:consumable",
    "create:fluid_container",
    "create:enchanted",
    "create:max_enchanted",
    "create:renamed",
    "create:damaged",
    "create:badly_damaged",
    "create:not_stackable",
    "create:equipable",
    "create:furnace_fuel",
    "create:washable",
    "create:hauntable",
    "create:crushable",
    "create:smeltable",
    "create:smokable",
    "create:blastable",
    "create:compostable",
];
fn attribute_data(kind: &str, value: Tag) -> Tag {
    Tag::compound([("type", Tag::String(kind.into())), ("value", value)])
}
fn attribute_label(data: &Tag) -> String {
    let kind = match data.get("type") {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let kind = kind
        .strip_prefix("create:")
        .unwrap_or(&kind)
        .replace('_', " ");
    match data.get("value") {
        Some(Tag::String(value)) => format!("{}: {}", kind, value.to_string_lossy()),
        Some(Tag::Int(value)) => format!("{kind}: {value}"),
        _ => kind,
    }
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Variant::from_id(id).map(tests::extra_for)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

    #[test]
    fn explicit_schedule_ghost_edits_preserve_unknown_data_and_target_real_slot() {
        let mut state = State::open(Variant::Schedule.id(), &extra_for(Variant::Schedule))
            .unwrap()
            .unwrap();
        let mut target = new_schedule_target("create:redstone_link");
        if let Some(Tag::Compound(data)) = target.get_mut("Data") {
            data.insert("Retained".into(), Tag::Int(73));
            data.insert(
                "Frequency".into(),
                Tag::List(vec![Tag::Compound(Default::default()); 2]),
            );
        }
        state.schedule.push(ScheduleEntry {
            instruction: new_schedule_target("create:destination"),
            conditions: vec![vec![target]],
        });
        state.schedule_condition = Some((0, 0));
        let stack = Tag::compound([
            ("id", Tag::String("minecraft:redstone".into())),
            ("count", Tag::Int(1)),
        ]);
        assert!(state.edit_schedule_ghost(1, stack.clone()));
        assert_eq!(state.schedule_ghost_items()[1], Some(&stack));
        assert_eq!(
            state
                .schedule_target()
                .unwrap()
                .get("Data")
                .unwrap()
                .get("Retained"),
            Some(&Tag::Int(73))
        );
        assert!(!state.edit_schedule_ghost(2, Tag::Compound(Default::default())));
    }

    #[test]
    fn manual_crafting_orders_allocate_concrete_stock_and_encode_nine_slots() {
        let mut state = State::open(
            Variant::StockKeeperRequest.id(),
            &extra_for(Variant::StockKeeperRequest),
        )
        .unwrap()
        .unwrap();
        let mut item = Writer::new();
        for value in [1, 4, 0, 0] {
            item.varint(value);
        }
        let wire = item.data;
        state.stock.push(StockEntry {
            name: "Stone".into(),
            stack: Stack::new(4, 1),
            wire: wire.clone(),
            amount: 8,
        });
        let ingredients = std::array::from_fn(|i| if i == 4 { vec![0] } else { Vec::new() });
        assert!(state.add_crafting_order(&ingredients, 3));
        assert!(!state.add_crafting_order(&ingredients, 6));
        assert_eq!(state.orders[0].amount, 3);
        let Click::Send(channel, bytes) = state.order_packet(false) else {
            panic!("missing crafting order")
        };
        assert_eq!(channel, "create:logistics_package_request");
        let mut r = Reader::new(&bytes);
        r.i64().unwrap();
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(decode_slot_767(&mut r).unwrap().unwrap().item, 4);
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 9);
        for i in 0..9 {
            assert_eq!(decode_slot_767(&mut r).unwrap().is_some(), i == 4);
            assert_eq!(r.varint().unwrap(), 1);
        }
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.string(32767).unwrap(), "");
        assert!(!r.bool().unwrap());
        assert_eq!(r.remaining(), 0);
    }

    pub(super) fn extra_for(v: Variant) -> Vec<u8> {
        let mut w = Writer::new();
        match v {
            Variant::SchematicTable | Variant::Toolbox | Variant::LinkedTypewriter => {
                w.i64(pack_block_pos([1, 64, 1]));
                w.nbt(&Tag::Compound(Default::default()));
            }
            Variant::Schematicannon
            | Variant::StockKeeperCategory
            | Variant::PackagePort
            | Variant::RedstoneRequester => w.i64(pack_block_pos([1, 64, 1])),
            Variant::Filter
            | Variant::AttributeFilter
            | Variant::PackageFilter
            | Variant::Schedule => w.varint(0),
            Variant::LinkedController => w.bytes(&[1, 1, 0, 0]),
            Variant::CraftingBlueprint => {
                w.varint(1);
                w.varint(0);
            }
            Variant::StockKeeperRequest => {
                w.bool(true);
                w.bool(false);
                w.i64(pack_block_pos([2, 65, 2]));
            }
            Variant::FactoryPanelSetItem => {
                w.i64(pack_block_pos([3, 66, 3]));
                w.varint(2);
            }
            Variant::AutocannonAmmoContainer => {
                w.bool(true);
                w.varint(5);
                w.bool(true);
                w.i64(pack_block_pos([4, 67, 4]));
            }
            Variant::VeinAtlas => {}
        }
        w.data
    }

    #[test]
    fn opens_all_seventeen_create_menus_and_handles_channels() {
        assert_eq!(IDS.len(), 17);
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            let mut st = State::open(id, &extra_for(v)).unwrap().unwrap();
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert!(st.slot_position(internal).is_some());
                }
            }
            st.set_data(0, 12);
            let _ = st.nodes((0.0, 0.0));
            let _ = st.status();
        }

        let mut req = State::open(
            "create:stock_keeper_request",
            &extra_for(Variant::StockKeeperRequest),
        )
        .unwrap()
        .unwrap();
        let mut stock = Writer::new();
        stock.bool(false);
        stock.i64(pack_block_pos([2, 65, 2]));
        stock.varint(1);
        stock.varint(0); // empty ItemStack
        stock.varint(42);
        assert!(
            req.payload(LOGISTICS_STOCK_RESPONSE_CHANNEL, &stock.data)
                .unwrap()
        );
        assert_eq!(req.stock_response_batches, 1);
        assert_eq!(req.stock_item_count, 1);

        let r = req.button_rect(0);
        let Click::Send(ch, _) = req.click((r[0] + 2.0, r[1] + 2.0), 0) else {
            panic!("expected stock request");
        };
        assert_eq!(ch, LOGISTICS_STOCK_REQUEST_CHANNEL);

        let mut ammo = State::open(
            Variant::AutocannonAmmoContainer.id(),
            &extra_for(Variant::AutocannonAmmoContainer),
        )
        .unwrap()
        .unwrap();
        let [x, y, _, _] = ammo.button_rect(1);
        let Click::Send(channel, data) = ammo.click((x + 2.0, y + 2.0), 0) else {
            panic!("expected tracer spacing update");
        };
        assert_eq!(channel, CBC_NEOFORGE_CHANNEL);
        assert_eq!(data, [7, 6]);
        assert!(matches!(ammo.click((x + 2.0, y + 2.0), 0), Click::Consumed));

        assert!(
            State::open("createoreexcavation:vein_atlas", &[1])
                .unwrap()
                .is_err()
        );
    }
    #[test]
    fn stock_catalog_selects_second_stack_and_orders_original_component_bytes() {
        let mut state = State::open(
            Variant::StockKeeperRequest.id(),
            &extra_for(Variant::StockKeeperRequest),
        )
        .unwrap()
        .unwrap();
        let mut w = Writer::new();
        w.bool(true);
        w.i64(pack_block_pos([2, 65, 2]));
        w.varint(2);
        for id in [4, 7] {
            for v in [1, id, 1, 0, 3, 42] {
                w.varint(v);
            }
            w.varint(64);
        }
        assert!(
            state
                .payload(LOGISTICS_STOCK_RESPONSE_CHANNEL, &w.data)
                .unwrap()
        );
        state.set_item_names(|s| if s.item == 7 { "Copper" } else { "Iron" }.into());
        assert_eq!(state.visible_items()[1].1.item, 7);
        assert!(matches!(state.click((12.0, 65.0), 0), Click::Consumed));
        state.address = "Depot B".into();
        let Click::Send(channel, bytes) = state.order_packet(false) else {
            panic!("missing order")
        };
        assert_eq!(channel, "create:logistics_package_request");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([2, 65, 2]));
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.bytes(6).unwrap(), &[1, 7, 1, 0, 3, 42]);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.string(128).unwrap(), "Depot B");
        assert!(!r.bool().unwrap());
        assert_eq!(r.remaining(), 0);
        let mut malformed = w.data.clone();
        malformed.push(1);
        assert!(
            state
                .payload(LOGISTICS_STOCK_RESPONSE_CHANNEL, &malformed)
                .is_err()
        );
        assert_eq!(state.stock.len(), 2);
        state.click((10.0, 25.0), 0);
        state.push_text("copper");
        assert_eq!(state.visible_items().len(), 1);
        assert_eq!(state.visible_items()[0].1.item, 7);
        let mut wrong = Writer::new();
        wrong.bool(true);
        wrong.i64(0);
        assert!(
            !state
                .payload(LOGISTICS_STOCK_RESPONSE_CHANNEL, &wrong.data)
                .unwrap()
        );
    }

    #[test]
    fn schedule_edits_preserve_other_condition_data_and_write_nested_java_codec() {
        let mut state = State::open(Variant::Schedule.id(), &extra_for(Variant::Schedule))
            .unwrap()
            .unwrap();
        let condition = Tag::compound([
            ("Id", Tag::String("create:powered".into())),
            ("Data", Tag::compound([("Retained", Tag::Int(37))])),
        ]);
        let instruction = Tag::compound([
            ("Id", Tag::String("create:destination".into())),
            ("Data", Tag::compound([("Text", Tag::String("Old".into()))])),
        ]);
        state
            .read_schedule(&Tag::compound([
                (
                    "Entries",
                    Tag::List(vec![Tag::compound([
                        ("Instruction", instruction),
                        (
                            "Conditions",
                            Tag::List(vec![Tag::List(vec![condition.clone()])]),
                        ),
                    ])]),
                ),
                ("Cyclic", Tag::Byte(0)),
                ("Progress", Tag::Int(3)),
            ]))
            .unwrap();
        state.schedule_text = "New Station".into();
        state.commit_schedule_text();
        let Click::Send(channel, bytes) = state.schedule_packet() else {
            panic!("missing schedule")
        };
        assert_eq!(channel, "create:configure_schedule");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 1);
        let instruction = r.nbt().unwrap();
        assert_eq!(
            instruction.get("Data").unwrap().get("Text"),
            Some(&Tag::String("New Station".into()))
        );
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.nbt().unwrap(), condition);
        assert!(!r.bool().unwrap());
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.remaining(), 0);
        let [x, y, _, _] = state.button_rect(0);
        state.click((x + 1.0, y + 1.0), 0);
        assert_eq!(state.schedule.len(), 2);
        assert_eq!(state.schedule_selected, 1);
    }

    #[test]
    fn filter_settings_use_exact_options_and_package_address_nbt() {
        let mut state = State::open(Variant::Filter.id(), &extra_for(Variant::Filter))
            .unwrap()
            .unwrap();
        let [x, y, _, _] = state.button_rect(3);
        assert!(
            matches!(state.click((x+1.0,y+1.0),0),Click::Send("create:configure_filter",data)if data==[3,0])
        );
        let mut package = State::open(
            Variant::PackageFilter.id(),
            &extra_for(Variant::PackageFilter),
        )
        .unwrap()
        .unwrap();
        package.address = "Workshop".into();
        let Click::Send(channel, bytes) = package.address_packet() else {
            panic!("missing address")
        };
        assert_eq!(channel, "create:configure_filter");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 8);
        assert!(r.bool().unwrap());
        assert_eq!(
            r.nbt().unwrap().get("Address"),
            Some(&Tag::String("Workshop".into()))
        );
        assert_eq!(r.remaining(), 0);
    }
    #[test]
    fn attribute_component_resolves_nonzero_registry_ids_and_commits_atomically() {
        let mut state = State::open(
            Variant::AttributeFilter.id(),
            &extra_for(Variant::AttributeFilter),
        )
        .unwrap()
        .unwrap();
        let mut bytes = Writer::new();
        bytes.varint(3);
        bytes.varint(100);
        bytes.bool(false);
        bytes.varint(200);
        bytes.string("c:ores");
        bytes.bool(true);
        bytes.varint(300);
        bytes.i32(2);
        bytes.bool(false);
        state.pending_attributes = Some(bytes.data);
        state
            .resolve_attributes(|registry, id| {
                assert_eq!(registry, "create:item_attribute_type");
                match id {
                    100 => Some("create:damaged".into()),
                    200 => Some("create:in_tag".into()),
                    300 => Some("create:book_copy".into()),
                    _ => None,
                }
            })
            .unwrap();
        assert_eq!(state.attributes.len(), 3);
        assert!(state.attributes[1].inverted);
        assert_eq!(
            state.attributes[1].data.get("value"),
            Some(&Tag::String("c:ores".into()))
        );
        assert_eq!(state.attributes[2].data.get("value"), Some(&Tag::Int(2)));
        assert!(state.pending_attributes.is_none());
        let mut bytes = Writer::new();
        bytes.varint(1);
        bytes.varint(400);
        bytes.varint(0);
        bytes.bool(false);
        state.pending_attributes = Some(bytes.data);
        assert!(
            state
                .resolve_attributes(|_, _| Some("create:has_enchant".into()))
                .is_err()
        );
        assert_eq!(state.attributes.len(), 3);
        assert!(state.pending_attributes.is_some());
    }

    #[test]
    fn attribute_candidates_send_selected_tag_and_inversion_then_clear_with_reference() {
        let mut state = State::open(
            Variant::AttributeFilter.id(),
            &extra_for(Variant::AttributeFilter),
        )
        .unwrap()
        .unwrap();
        let mut stack = Stack::new(4, 1);
        stack.added.push((component::DAMAGE, Component::Int(7)));
        state.update_attribute_candidates(
            Some(&stack),
            "minecraft:iron_pickaxe",
            &["c:ores".into(), "c:ingots".into()],
        );
        assert_eq!(state.attribute_reference_slot(), Some(300));
        assert!(state.attribute_candidates.len() >= 3);
        let Click::Send(channel, bytes) = state.click((45.0, 38.0), 1) else {
            panic!("missing selected attribute")
        };
        assert_eq!(channel, "create:configure_filter");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 7);
        assert!(r.bool().unwrap());
        let tag = r.nbt().unwrap();
        let attr = tag.get("attribute").unwrap();
        assert_eq!(attr.get("type"), Some(&Tag::String("create:in_tag".into())));
        assert_eq!(attr.get("value"), Some(&Tag::String("c:ingots".into())));
        assert_eq!(r.remaining(), 0);
        assert!(state.attributes[0].inverted);
        state.update_attribute_candidates(None, "", &[]);
        assert!(state.attribute_candidates.is_empty());
        assert!(matches!(state.click((45.0, 38.0), 0), Click::Consumed));
    }

    #[test]
    fn schedule_editor_selects_real_waits_and_bounds_source_configuration_fields() {
        let mut state = State::open(Variant::Schedule.id(), &extra_for(Variant::Schedule))
            .unwrap()
            .unwrap();
        state.click((140.0, 20.0), 0); // Add stop.
        state.click((225.0, 20.0), 0); // First actual condition.
        assert_eq!(state.schedule_condition, Some((0, 0)));
        state.click((390.0, 64.0), 0);
        state.click((390.0, 82.0), 0);
        let data = state.schedule_target().unwrap().get("Data").unwrap();
        assert_eq!(data.get("Value"), Some(&Tag::Int(6)));
        assert_eq!(data.get("TimeUnit"), Some(&Tag::Int(2)));
        for _ in 0..130 {
            state.click((390.0, 64.0), 0);
        }
        assert_eq!(
            state
                .schedule_target()
                .unwrap()
                .get("Data")
                .unwrap()
                .get("Value"),
            Some(&Tag::Int(120))
        );
        state.click((225.0, 40.0), 0); // Time of day.
        assert_eq!(
            schedule_kind(state.schedule_target().unwrap()),
            "create:time_of_day"
        );
        state.click((390.0, 64.0), 0);
        assert_eq!(
            state
                .schedule_target()
                .unwrap()
                .get("Data")
                .unwrap()
                .get("Hour"),
            Some(&Tag::Int(9))
        );
        state.click((225.0, 122.0), 0); // AND.
        assert_eq!(state.schedule_condition, Some((0, 1)));
        state.click((225.0, 142.0), 0); // OR.
        assert_eq!(state.schedule_condition, Some((1, 0)));
        state.click((225.0, 162.0), 0);
        assert_eq!(state.schedule_condition, None);
        assert_eq!(state.schedule[0].conditions.len(), 1);
        assert_eq!(state.schedule[0].conditions[0].len(), 2);
        state.click((225.0, 40.0), 1); // Destination -> throttle.
        state.click((225.0, 64.0), 0);
        assert_eq!(
            schedule_kind(state.schedule_target().unwrap()),
            "create:throttle"
        );
        assert_eq!(
            state
                .schedule_target()
                .unwrap()
                .get("Data")
                .unwrap()
                .get("Value"),
            Some(&Tag::Int(95))
        );
        let Click::Send(channel, bytes) = state.schedule_packet() else {
            panic!("missing schedule");
        };
        assert_eq!(channel, "create:configure_schedule");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(schedule_kind(&r.nbt().unwrap()), "create:throttle");
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(schedule_kind(&r.nbt().unwrap()), "create:time_of_day");
        assert_eq!(schedule_kind(&r.nbt().unwrap()), "create:delay");
        assert!(r.bool().unwrap());
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn requester_keeps_synced_amounts_and_sends_fixed_width_integer_list() {
        let mut state = State::open(
            Variant::RedstoneRequester.id(),
            &extra_for(Variant::RedstoneRequester),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(state.requester_packet(), Click::Consumed));
        state.sync_block_entity(&Tag::compound([
            ("EncodedAddress", Tag::String("Depot B".into())),
            ("AllowPartial", Tag::Byte(1)),
            (
                "EncodedRequest",
                Tag::compound([(
                    "ordered_stacks",
                    Tag::compound([(
                        "entries",
                        Tag::List(vec![
                            Tag::compound([("count", Tag::Int(44))]),
                            Tag::compound([("count", Tag::Int(7))]),
                        ]),
                    )]),
                )]),
            ),
        ]));
        assert!(state.wheel((28.0, 30.0), 1.0));
        let [x, y, _, _] = state.button_rect(1);
        state.click((x + 1.0, y + 1.0), 0);
        let Click::Send(channel, bytes) = state.requester_packet() else {
            panic!("missing requester");
        };
        assert_eq!(channel, "create:configure_redstone_requester");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([1, 64, 1]));
        assert_eq!(r.string(32767).unwrap(), "Depot B");
        assert!(!r.bool().unwrap());
        assert_eq!(r.varint().unwrap(), 9);
        assert_eq!(r.i32().unwrap(), 45);
        assert_eq!(r.i32().unwrap(), 7);
        for _ in 2..9 {
            assert_eq!(r.i32().unwrap(), 1);
        }
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn schematicannon_panel_and_inventory_fit_the_gui_scale_three_viewport() {
        let state = State::open(
            Variant::Schematicannon.id(),
            &extra_for(Variant::Schematicannon),
        )
        .unwrap()
        .unwrap();
        // 1280x720 at scale 3 gives a logical viewport at least 426x240.
        let (w, h) = state.variant.size();
        assert!(w <= 426.0 && h <= 240.0);
        for slot in (0..36).chain(300..305) {
            let (x, y) = state.slot_position(slot).unwrap();
            assert!(x >= 1.0 && y >= 1.0 && x + 17.0 <= w && y + 17.0 <= h);
        }
        for i in 0..state.buttons().len() {
            let [x, y, bw, bh] = state.button_rect(i);
            assert!(x >= 0.0 && y >= 0.0 && x + bw <= w && y + bh <= h);
        }
    }

    #[test]
    fn schematicannon_options_keep_synced_toggles_and_controls_clear_slots() {
        let mut state = State::open(
            Variant::Schematicannon.id(),
            &extra_for(Variant::Schematicannon),
        )
        .unwrap()
        .unwrap();
        let [x, y, _, _] = state.button_rect(4);
        assert!(matches!(
            state.click((x + 1.0, y + 1.0), 0),
            Click::Consumed
        ));
        state.sync_block_entity(&Tag::compound([(
            "Options",
            Tag::compound([
                ("replace_mode", Tag::Int(2)),
                ("skip_missing", Tag::Byte(1)),
                ("replace_block_entities", Tag::Byte(1)),
            ]),
        )]));
        let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), 0) else {
            panic!("missing cannon option");
        };
        assert_eq!(channel, "create:configure_schematicannon");
        assert_eq!(bytes, [4, 0]);
        assert!(state.cannon_replace_entities);
        assert_eq!(state.cannon_replace, 2);
        let [x, y, _, _] = state.button_rect(6);
        assert!(
            matches!(state.click((x+1.0,y+1.0),0),Click::Send("create:configure_schematicannon",b) if b==[6,1])
        );
        for variant in [
            Variant::Schematicannon,
            Variant::RedstoneRequester,
            Variant::Schedule,
        ] {
            let state = State::open(variant.id(), &extra_for(variant))
                .unwrap()
                .unwrap();
            for node in state
                .nodes((0.0, 0.0))
                .into_iter()
                .filter(|n| matches!(n.kind, Kind::Button))
            {
                for slot in (0..36).chain(300..300 + state.slot_count()) {
                    if let Some((x, y)) = state.slot_position(slot) {
                        let [nx, ny, nw, nh] = node.rect;
                        assert!(
                            nx + nw <= x || nx >= x + 16.0 || ny + nh <= y || ny >= y + 16.0,
                            "{} overlaps slot {}",
                            node.id,
                            slot
                        );
                    }
                }
            }
        }
    }

    fn schedule_with_redstone_link(frequency: Vec<Tag>) -> State {
        let mut state = State::open(Variant::Schedule.id(), &extra_for(Variant::Schedule))
            .unwrap()
            .unwrap();
        let mut target = new_schedule_target("create:redstone_link");
        if let Some(Tag::Compound(data)) = target.get_mut("Data") {
            data.insert("Frequency".into(), Tag::List(frequency));
        }
        state.schedule.push(ScheduleEntry {
            instruction: new_schedule_target("create:destination"),
            conditions: vec![vec![target]],
        });
        state.schedule_condition = Some((0, 0));
        state
    }

    fn stock_stack_tag(id: &str) -> Tag {
        Tag::compound([("id", Tag::String(id.into())), ("count", Tag::Int(1))])
    }

    fn category_state() -> State {
        let mut state = State::open(
            Variant::StockKeeperCategory.id(),
            &extra_for(Variant::StockKeeperCategory),
        )
        .unwrap()
        .unwrap();
        state.sync_block_entity(&Tag::compound([(
            "Categories",
            Tag::List(vec![stock_stack_tag("minecraft:stone")]),
        )]));
        assert!(state.block_settings_loaded);
        state
    }

    fn click_category_button(state: &mut State, action: &str) {
        let idx = state
            .buttons()
            .iter()
            .position(|(id, _)| *id == action)
            .unwrap();
        let [x, y, _, _] = state.button_rect(idx);
        assert!(matches!(
            state.click((x + 1.0, y + 1.0), 0),
            Click::Consumed
        ));
    }

    fn rename_first_category_and_apply(state: &mut State, name: &str) {
        click_category_button(state, "category_edit");
        state.category_name = name.into();
        click_category_button(state, "category_save");
    }

    #[test]
    fn schedule_ghost_edit_changes_only_the_targeted_slot_and_keeps_other_entry_nbt() {
        let first = Tag::compound([
            ("id", Tag::String("minecraft:stone".into())),
            ("count", Tag::Int(1)),
            ("components", Tag::compound([("minecraft:damage", Tag::Int(4))])),
        ]);
        let second = Tag::compound([
            ("id", Tag::String("minecraft:dirt".into())),
            ("count", Tag::Int(1)),
            ("UnknownKey", Tag::Int(11)),
        ]);
        let mut state = schedule_with_redstone_link(vec![first.clone(), second.clone()]);
        let replacement = stock_stack_tag("minecraft:redstone");
        assert!(state.edit_schedule_ghost(0, replacement.clone()));
        assert_eq!(
            state.schedule_ghost_items(),
            vec![Some(&replacement), Some(&second)]
        );
        assert!(state.edit_schedule_ghost(1, first.clone()));
        assert_eq!(
            state.schedule_ghost_items(),
            vec![Some(&replacement), Some(&first)]
        );
    }

    #[test]
    fn empty_schedule_never_accepts_a_ghost_edit_and_server_snapshots_keep_ghosts() {
        let mut empty = State::open(Variant::Schedule.id(), &extra_for(Variant::Schedule))
            .unwrap()
            .unwrap();
        assert!(empty.schedule_ghost_items().is_empty());
        assert!(!empty.edit_schedule_ghost(0, stock_stack_tag("minecraft:stone")));
        assert!(empty.schedule_ghost_items().is_empty());

        let kept = stock_stack_tag("minecraft:stone");
        let mut state = schedule_with_redstone_link(vec![kept.clone(), kept.clone()]);
        state.sync_block_entity(&Tag::Compound(Default::default()));
        assert_eq!(
            state.schedule_ghost_items(),
            vec![Some(&kept), Some(&kept)]
        );
        assert!(!state.edit_schedule_ghost(0, Tag::String("not a stack".into())));
        assert_eq!(
            state.schedule_ghost_items(),
            vec![Some(&kept), Some(&kept)]
        );
    }

    #[test]
    fn category_rename_apply_flushes_exactly_one_packet_then_clears_dirty() {
        let mut state = category_state();
        assert!(!state.category_dirty);
        rename_first_category_and_apply(&mut state, "Tools");
        assert!(state.category_dirty);
        assert!(state.take_category_apply());

        let mut resolved_names = Vec::new();
        let click = state.flush_categories(|tag| {
            resolved_names.push(category_name(tag));
            Some((Stack::new(1, 1), vec![0xAA]))
        });
        let Click::Send(channel, bytes) = click else {
            panic!("missing category packet")
        };
        assert_eq!(channel, "create:configure_stock_keeper_categories");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.i64().unwrap(), pack_block_pos([1, 64, 1]));
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.rest(), [0xAA]);
        assert_eq!(resolved_names, ["Tools"]);
        assert!(!state.category_dirty);
    }

    #[test]
    fn category_second_flush_after_apply_emits_nothing() {
        let mut state = category_state();
        rename_first_category_and_apply(&mut state, "Tools");
        assert!(state.take_category_apply());
        let resolve = |_: &Tag| Some((Stack::new(1, 1), vec![0xAA]));
        assert!(matches!(
            state.flush_categories(resolve),
            Click::Send(..)
        ));
        assert!(!state.take_category_apply());
        assert!(matches!(state.close_categories(resolve), Click::Ignored));
    }

    #[test]
    fn unresolved_category_flush_does_not_send_and_keeps_data_dirty() {
        let mut state = category_state();
        rename_first_category_and_apply(&mut state, "Tools");
        assert!(state.take_category_apply());
        assert!(matches!(
            state.flush_categories(|_| None),
            Click::Consumed
        ));
        assert!(state.category_dirty);
        assert!(matches!(state.close_categories(|_| None), Click::Consumed));
        assert!(state.category_dirty);
        assert_eq!(state.categories.len(), 1);
        assert_eq!(category_name(&state.categories[0].persistent), "Tools");
        assert!(state.categories[0].resolved.is_none());
        assert!(matches!(
            state.flush_categories(|_| Some((Stack::new(1, 1), vec![0xAA]))),
            Click::Send(..)
        ));
        assert!(!state.category_dirty);
    }

    // create-ac0c444/AttributeFilterScreen.java, AttributeFilterWhitelistMode.java,
    // FilterScreenPacket.java, ItemAttribute.java and InTagAttribute.java.
    #[test]
    fn attribute_filter_disables_current_mode_and_duplicate_inversions() {
        let mut state = State::open("create:attribute_filter", &[0])
            .unwrap()
            .unwrap();
        let mode_button = |state: &State, id: &str| {
            state
                .nodes((0.0, 0.0))
                .into_iter()
                .find(|node| node.id == id)
                .unwrap()
        };
        let any = mode_button(&state, "create:attribute_filter-whitelist");
        let all = mode_button(&state, "create:attribute_filter-whitelist2");
        let any_point = (any.rect[0] + 1.0, any.rect[1] + 1.0);
        let all_point = (all.rect[0] + 1.0, all.rect[1] + 1.0);
        assert!(!any.enabled);
        assert!(all.enabled);
        assert!(matches!(state.click(any_point, 0), Click::Consumed));
        assert!(matches!(
            state.click(all_point, 0),
            Click::Send("create:configure_filter", bytes) if bytes == [1, 0]
        ));
        assert!(!mode_button(&state, "create:attribute_filter-whitelist2").enabled);

        state.update_attribute_candidates(
            Some(&Stack::new(4, 1)),
            "minecraft:stone",
            &["c:stones".into()],
        );
        let candidate = (45.0, 20.0);
        let Click::Send("create:configure_filter", bytes) = state.click(candidate, 1) else {
            panic!("the first inverted attribute should be sent");
        };
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 7);
        assert!(r.bool().unwrap());
        let tag = r.nbt().unwrap();
        assert_eq!(
            tag.get("attribute").unwrap().get("value"),
            Some(&Tag::String("c:stones".into()))
        );
        assert_eq!(r.remaining(), 0);
        assert!(matches!(state.click(candidate, 0), Click::Consumed));
        assert!(matches!(state.click(candidate, 1), Click::Consumed));
        assert!(!mode_button(&state, "create-attribute-candidate-0").enabled);
        assert_eq!(state.attributes.len(), 1);
        assert!(state.attributes[0].inverted);
    }

    // create-ac0c444/FactoryPanelSetItemMenu.java and FactoryPanelSetItemScreen.java.
    #[test]
    fn factory_panel_confirm_closes_without_clearing_the_ghost_slot() {
        let mut state = State::open(
            "create:factory_panel_set_item",
            &extra_for(Variant::FactoryPanelSetItem),
        )
        .unwrap()
        .unwrap();
        assert_eq!(state.incoming_slot(35), Some(8));
        assert_eq!(state.incoming_slot(36), Some(300));
        assert_eq!(state.slot_position(300), Some((74.0, 28.0)));
        assert_eq!(state.incoming_slot(37), None);

        let nodes = state.nodes((0.0, 0.0));
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].id, "create:factory_panel_set_item-confirm");
        let [x, y, _, _] = nodes[0].rect;
        let point = (x + 1.0, y + 1.0);
        assert!(state.confirm_at(point, 0));
        assert!(!state.confirm_at(point, 1));
        assert!(!state.confirm_at((75.0, 29.0), 0));
        assert!(matches!(state.click(point, 0), Click::Consumed));
        assert!(matches!(state.before_close(), Click::Ignored));
    }

    // create-ac0c444/PackagePortMenu.java.
    #[test]
    fn package_port_keeps_two_rows_before_the_player_inventory() {
        let mut extra = Writer::new();
        extra.i64(pack_block_pos([-7, 71, 16]));
        let state = State::open("create:package_port", &extra.data)
            .unwrap()
            .unwrap();
        assert_eq!(state.context_target(), Some([-7, 71, 16]));
        assert_eq!(state.wire_slot_count(), 54);
        for (wire, local, point) in [
            (0, 300, (27.0, 9.0)),
            (8, 308, (171.0, 9.0)),
            (9, 309, (27.0, 27.0)),
            (17, 317, (171.0, 27.0)),
            (18, 9, (38.0, 108.0)),
            (44, 35, (182.0, 144.0)),
            (45, 0, (38.0, 166.0)),
            (53, 8, (182.0, 166.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(local));
            assert_eq!(state.slot_position(local), Some(point));
        }
        assert_eq!(state.incoming_slot(54), None);
    }

    // create-ac0c444/SchematicTableMenu.java.
    #[test]
    fn schematic_table_reads_block_snapshot_before_exposing_input_and_output() {
        let mut extra = Writer::new();
        extra.i64(pack_block_pos([13, 90, -25]));
        assert!(State::open("create:schematic_table", &extra.data).unwrap().is_err());
        let mut wrong_tag = extra.data.clone();
        wrong_tag.extend_from_slice(&[3, 0, 0, 0, 1]); // Network TAG_Int.
        assert!(State::open("create:schematic_table", &wrong_tag).unwrap().is_err());

        extra.nbt(&Tag::Compound(Default::default()));
        let state = State::open("create:schematic_table", &extra.data)
            .unwrap()
            .unwrap();
        assert_eq!(state.context_target(), Some([13, 90, -25]));
        assert_eq!(state.incoming_slot(0), Some(300));
        assert_eq!(state.slot_position(300), Some((21.0, 59.0)));
        assert_eq!(state.incoming_slot(1), Some(301));
        assert_eq!(state.slot_position(301), Some((166.0, 59.0)));
        assert_eq!(state.incoming_slot(2), Some(9));
        extra.data.push(0);
        assert!(State::open("create:schematic_table", &extra.data).unwrap().is_err());
    }

    // create-ac0c444/ToolboxScreen.java, ToolboxMenu.java and ToolboxDisposeAllPacket.java.
    #[test]
    fn toolbox_deposit_uses_center_control_and_packed_position() {
        let pos_bytes = [0xff, 0xff, 0xff, 0x80, 0x00, 0x00, 0x30, 0x40];
        assert!(State::open("create:toolbox", &pos_bytes).unwrap().is_err());
        let mut extra = pos_bytes.to_vec();
        extra.extend_from_slice(&[10, 0]); // Empty network TAG_Compound.
        let mut state = State::open("create:toolbox", &extra).unwrap().unwrap();
        assert_eq!(state.context_target(), Some([-2, 64, 3]));
        assert_eq!(state.incoming_slot(4), Some(304));
        assert_eq!(state.slot_position(304), Some((112.0, 31.0)));
        assert_eq!(state.incoming_slot(7), Some(307));
        assert_eq!(state.slot_position(307), Some((-10000.0, -10000.0)));
        assert_eq!(state.incoming_slot(32), Some(9));

        let point = (112.0, 70.0); // One pixel inside the Java deposit control.
        assert!(matches!(
            state.click(point, 0),
            Click::Send("create:toolbox_dispose_all", bytes) if bytes == pos_bytes
        ));
        assert!(matches!(state.click(point, 1), Click::Ignored));
        assert!(matches!(state.click((113.0, 32.0), 0), Click::Ignored));
    }

    fn assert_create_open_extra_bounds(variant: Variant, extra: &[u8]) {
        let id = variant.id();
        for end in 0..extra.len() {
            assert!(State::open(id, &extra[..end]).unwrap().is_err(), "{id}: {end}");
        }
        let mut trailing = extra.to_vec();
        trailing.push(0);
        assert!(State::open(id, &trailing).unwrap().is_err(), "{id}");
    }

    #[test]
    fn cbc_ammo_container_decodes_both_hosts_and_uses_java_slot_order() {
        // AutocannonAmmoContainerMenu.getClientMenu and AutocannonAmmoContainerScreen.
        let variant = Variant::AutocannonAmmoContainer;
        let id = variant.id();
        let pos = [-8, 62, -19];
        let mut block = Writer::new();
        block.bool(true);
        block.varint(5);
        block.bool(true);
        block.i64(pack_block_pos(pos));
        let mut item = Writer::new();
        item.bool(false);
        item.varint(2);
        item.bool(false);
        for field in [1, 7, 0, 0] {
            item.varint(field);
        }

        for (extra, host, player_x, initial) in [
            (block.data.as_slice(), Some(pos), 18.0, 5),
            (item.data.as_slice(), None, 8.0, 2),
        ] {
            let mut state = State::open(id, extra).unwrap().unwrap();
            assert_create_open_extra_bounds(variant, extra);
            assert_eq!(state.context_target(), host);
            assert_eq!(state.tracer_spacing, initial);
            assert_eq!(state.wire_slot_count(), 38);
            for (wire, internal, at) in [
                (0, 300, (32.0, 26.0)),
                (1, 301, (59.0, 26.0)),
                (2, 9, (player_x, 105.0)),
                (28, 35, (player_x + 144.0, 141.0)),
                (29, 0, (player_x, 163.0)),
                (37, 8, (player_x + 144.0, 163.0)),
            ] {
                assert_eq!(state.incoming_slot(wire), Some(internal));
                assert_eq!(state.slot_position(internal), Some(at));
            }
            assert_eq!(state.incoming_slot(38), None);

            // Container data index 0 supplies the initial 1..=6 ScrollInput state.
            state.set_data(1, 6);
            assert_eq!(state.tracer_spacing, initial);
            state.set_data(0, 9);
            assert_eq!(state.tracer_spacing, 6);
            let [x, y, _, _] = state.button_rect(0);
            assert!(matches!(
                state.click((x + 1.0, y + 1.0), 0),
                Click::Send(CBC_NEOFORGE_CHANNEL, bytes) if bytes == [7, 5]
            ));
        }
        // ItemStack.STREAM_CODEC rejects an empty stack in the item-backed branch.
        assert!(State::open(id, &[0, 2, 0, 0]).unwrap().is_err());
    }

    #[test]
    fn create_ore_vein_atlas_reads_menu_properties_and_toggles_visibility_locally() {
        // OreVeinAtlasMenu and OreVeinAtlasScreen.toggleHide, with no selected vein.
        let variant = Variant::VeinAtlas;
        let id = variant.id();
        let mut state = State::open(id, &[]).unwrap().unwrap();
        assert!(State::open(id, &[0]).unwrap().is_err());
        assert_eq!(variant.size(), (282.0, 182.0));
        assert!(state.hides_inventory());
        assert_eq!(state.wire_slot_count(), 0);
        assert_eq!(state.incoming_slot(0), None);
        assert_eq!(state.slot_position(0), None);
        state.set_data(0, 34_464);
        state.set_data(1, 1);
        state.set_data(2, 1);
        state.set_data(3, 7);
        assert_eq!(state.status()["vein_finite_base"], json!(100_000));
        assert_eq!(state.status()["vein_default_infinite"], json!(true));

        assert_eq!(state.button_rect(0), [118.0, 9.0, 16.0, 16.0]);
        assert!(!state.show_hidden_veins);
        let toggle = (119.0, 10.0);
        assert!(matches!(state.click(toggle, 0), Click::Consumed));
        assert!(state.show_hidden_veins);
        assert!(matches!(state.click(toggle, 0), Click::Consumed));
        assert!(!state.show_hidden_veins);
    }

    #[test]
    fn simulated_typewriter_requires_snapshot_and_orders_hotbar_first() {
        // LinkedTypewriterMenuCommon, LinkedTypewriterMenuImpl and LinkedTypewriterScreen.
        let variant = Variant::LinkedTypewriter;
        let pos = [-39, 85, 17];
        let mut extra = Writer::new();
        extra.i64(pack_block_pos(pos));
        extra.nbt(&Tag::compound([("synthetic", Tag::Int(12))]));
        let state = State::open(variant.id(), &extra.data).unwrap().unwrap();
        assert_create_open_extra_bounds(variant, &extra.data);
        let mut bad = Writer::new();
        bad.i64(pack_block_pos(pos));
        bad.nbt(&Tag::Int(12));
        assert!(State::open(variant.id(), &bad.data).unwrap().is_err());

        assert_eq!(variant.size(), (246.0, 127.0));
        assert_eq!(state.context_target(), Some(pos));
        assert_eq!(state.wire_slot_count(), 38);
        for (wire, internal, point) in [
            (0, 0, (38.0, 117.0)),
            (8, 8, (182.0, 117.0)),
            (9, 9, (38.0, 59.0)),
            (35, 35, (182.0, 95.0)),
            (36, 300, (105.0, 1.0)),
            (37, 301, (123.0, 1.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(internal));
            assert_eq!(state.slot_position(internal), Some(point));
        }
        assert_eq!(state.incoming_slot(38), None);
    }

    #[test]
    fn create_blueprint_retains_target_and_places_recipe_ghosts_and_controls() {
        // BlueprintMenu, MenuBase, BlueprintScreen and ClearMenuPacket.
        let id = "create:crafting_blueprint";
        let extra = [0x82, 1, 3]; // Entity 130, section 3.
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_eq!(state.blueprint_target, Some((130, 3)));
        assert_eq!(state.variant.size(), (179.0, 221.0));
        for (wire, slot, point) in [
            (0, 9, (8.0, 131.0)),
            (27, 0, (8.0, 189.0)),
            (36, 300, (29.0, 21.0)),
            (40, 304, (47.0, 39.0)),
            (44, 308, (65.0, 57.0)),
            (45, 309, (123.0, 40.0)),
            (46, 310, (135.0, 57.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.slot_position(slot), Some(point));
        }
        assert_eq!(state.incoming_slot(47), None);
        assert!(matches!(
            state.click((118.0, 86.0), 0),
            Click::Send("create:clear_container", bytes) if bytes.is_empty()
        ));
        assert!(state.confirm_at((147.0, 86.0), 0));
        assert!(!state.confirm_at((147.0, 86.0), 1));
        assert_create_open_extra_bounds(Variant::CraftingBlueprint, &extra);
    }

    #[test]
    fn create_linked_controller_uses_paired_ghosts_without_consuming_carried_stack() {
        // LinkedControllerMenu, HeldItemGhostItemMenu, GhostItemMenu and LinkedControllerScreen.
        let id = "create:linked_controller";
        let extra = [1, 42, 0, 0]; // Required stack, empty patch.
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_eq!(state.controller_stack, Some(Stack::new(42, 1)));
        assert_eq!(state.variant.size(), (179.0, 221.0));
        let expected_x = [12.0, 36.0, 60.0, 84.0, 119.0, 143.0];
        for (pair, x) in expected_x.into_iter().enumerate() {
            for (row, y) in [34.0, 52.0].into_iter().enumerate() {
                let index = pair * 2 + row;
                assert_eq!(state.incoming_slot(36 + index), Some(300 + index));
                assert_eq!(state.slot_position(300 + index), Some((x, y)));
            }
        }
        assert_eq!(state.incoming_slot(48), None);
        assert!(state.blocks_controller_slot(4, 4, Input::Pickup));
        assert!(!state.blocks_controller_slot(4, 4, Input::Throw));
        assert!(!state.blocks_controller_slot(4, 4, Input::Clone));
        assert!(!state.blocks_controller_slot(5, 4, Input::Pickup));
        let carried = ItemStack {
            item: "minecraft:redstone".into(),
            count: 32,
            damage: 0,
            extra: None,
        };
        for slot in [300, 301] {
            let ghost = state.ghost_edit(slot, Input::Pickup, Some(&carried)).unwrap().unwrap();
            assert_eq!(ghost.item, carried.item);
            assert_eq!(ghost.count, 1);
        }
        assert_eq!(carried.count, 32);
        assert_eq!(state.ghost_edit(301, Input::Pickup, None), Some(None));
        assert_eq!(state.ghost_edit(301, Input::Throw, Some(&carried)), None);
        assert_eq!(state.ghost_edit(312, Input::Pickup, Some(&carried)), None);
        assert!(matches!(
            state.click((118.0, 86.0), 0),
            Click::Send("create:clear_container", bytes) if bytes.is_empty()
        ));
        assert!(state.confirm_at((147.0, 86.0), 0));
        assert!(State::open(id, &[0]).unwrap().is_err());
        assert_create_open_extra_bounds(Variant::LinkedController, &extra);
    }
}
