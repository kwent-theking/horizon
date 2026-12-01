//! Remaining Applied Energistics 2 menus: bus/interface/pattern configuration,
//! pattern encoding & access terminals, autocrafting flow, and network status.

use super::ae2::{Click, Key, inventory_locator_slot};
use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    scoreboard::{comp_text, tag_to_json},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::decode_slot_767,
};
use winit::keyboard::KeyCode;

const TOOLBOX_SLOTS: usize = 9;
const AE2_CONFIG_VALUE: &str = "ae2:config_value";

pub(super) const CELL_WORKBENCH_ID: &str = "ae2:cellworkbench";
pub(super) const IMPORT_BUS_ID: &str = "ae2:import_bus";
pub(super) const EXPORT_BUS_ID: &str = "ae2:export_bus";
pub(super) const STORAGE_BUS_ID: &str = "ae2:storagebus";
pub(super) const INTERFACE_ID: &str = "ae2:interface";
pub(super) const PATTERN_PROVIDER_ID: &str = "ae2:pattern_provider";
pub(super) const FORMATION_PLANE_ID: &str = "ae2:formationplane";
pub(super) const STORAGE_LEVEL_EMITTER_ID: &str = "ae2:storage_level_emitter";
pub(super) const ENERGY_LEVEL_EMITTER_ID: &str = "ae2:energy_level_emitter";
pub(super) const CRAFTING_TERM_ID: &str = "ae2:craftingterm";
pub(super) const WIRELESS_CRAFTING_TERM_ID: &str = "ae2:wirelesscraftingterm";
pub(super) const PATTERN_TERM_ID: &str = "ae2:patternterm";
pub(super) const PATTERN_ACCESS_TERM_ID: &str = "ae2:patternaccessterminal";
pub(super) const SET_STOCK_AMOUNT_ID: &str = "ae2:set_stock_amount";
pub(super) const CRAFT_AMOUNT_ID: &str = "ae2:craftamount";
pub(super) const CRAFT_CONFIRM_ID: &str = "ae2:craftconfirm";
pub(super) const CRAFTING_CPU_ID: &str = "ae2:craftingcpu";
pub(super) const CRAFTING_STATUS_ID: &str = "ae2:craftingstatus";
pub(super) const NETWORK_STATUS_ID: &str = "ae2:networkstatus";
pub(super) const CONTROLLER_NETWORK_STATUS_ID: &str = "ae2:controller_networkstatus";

pub(super) const IDS: [&str; 20] = [
    CELL_WORKBENCH_ID,
    IMPORT_BUS_ID,
    EXPORT_BUS_ID,
    STORAGE_BUS_ID,
    INTERFACE_ID,
    PATTERN_PROVIDER_ID,
    FORMATION_PLANE_ID,
    STORAGE_LEVEL_EMITTER_ID,
    ENERGY_LEVEL_EMITTER_ID,
    CRAFTING_TERM_ID,
    WIRELESS_CRAFTING_TERM_ID,
    PATTERN_TERM_ID,
    PATTERN_ACCESS_TERM_ID,
    SET_STOCK_AMOUNT_ID,
    CRAFT_AMOUNT_ID,
    CRAFT_CONFIRM_ID,
    CRAFTING_CPU_ID,
    CRAFTING_STATUS_ID,
    NETWORK_STATUS_ID,
    CONTROLLER_NETWORK_STATUS_ID,
];

pub(super) const PATTERN_ACCESS_CHANNEL: &str = "ae2:pattern_access_terminal";
pub(super) const CLEAR_PATTERN_ACCESS_CHANNEL: &str = "ae2:clear_pattern_access_terminal";
pub(super) const CRAFT_CONFIRM_PLAN_CHANNEL: &str = "ae2:craft_confirm_plan";
pub(super) const CRAFTING_STATUS_CHANNEL: &str = "ae2:crafting_status";
pub(super) const CRAFTING_JOB_STATUS_CHANNEL: &str = "ae2:crafting_job_status";
pub(super) const NETWORK_STATUS_CHANNEL: &str = "ae2:network_status";
const AE2_LINK_STATUS: &str = "ae2:set_link_status";

pub(super) const CONFIRM_AUTO_CRAFT_CHANNEL: &str = "ae2:confirm_auto_craft";
pub(super) const QUICK_MOVE_PATTERN_CHANNEL: &str = "ae2:quick_move_pattern";
pub(super) const SWAP_SLOTS_CHANNEL: &str = "ae2:swap_slots";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    CellWorkbench,
    ImportBus,
    ExportBus,
    StorageBus,
    Interface,
    PatternProvider,
    FormationPlane,
    StorageLevelEmitter,
    EnergyLevelEmitter,
    CraftingTerm,
    WirelessCraftingTerm,
    PatternTerm,
    PatternAccessTerm,
    SetStockAmount,
    CraftAmount,
    CraftConfirm,
    CraftingCpu,
    CraftingStatus,
    NetworkStatus,
    ControllerNetworkStatus,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            CELL_WORKBENCH_ID => Self::CellWorkbench,
            IMPORT_BUS_ID => Self::ImportBus,
            EXPORT_BUS_ID => Self::ExportBus,
            STORAGE_BUS_ID => Self::StorageBus,
            INTERFACE_ID => Self::Interface,
            PATTERN_PROVIDER_ID => Self::PatternProvider,
            FORMATION_PLANE_ID => Self::FormationPlane,
            STORAGE_LEVEL_EMITTER_ID => Self::StorageLevelEmitter,
            ENERGY_LEVEL_EMITTER_ID => Self::EnergyLevelEmitter,
            CRAFTING_TERM_ID => Self::CraftingTerm,
            WIRELESS_CRAFTING_TERM_ID => Self::WirelessCraftingTerm,
            PATTERN_TERM_ID => Self::PatternTerm,
            PATTERN_ACCESS_TERM_ID => Self::PatternAccessTerm,
            SET_STOCK_AMOUNT_ID => Self::SetStockAmount,
            CRAFT_AMOUNT_ID => Self::CraftAmount,
            CRAFT_CONFIRM_ID => Self::CraftConfirm,
            CRAFTING_CPU_ID => Self::CraftingCpu,
            CRAFTING_STATUS_ID => Self::CraftingStatus,
            NETWORK_STATUS_ID => Self::NetworkStatus,
            CONTROLLER_NETWORK_STATUS_ID => Self::ControllerNetworkStatus,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::CellWorkbench => CELL_WORKBENCH_ID,
            Self::ImportBus => IMPORT_BUS_ID,
            Self::ExportBus => EXPORT_BUS_ID,
            Self::StorageBus => STORAGE_BUS_ID,
            Self::Interface => INTERFACE_ID,
            Self::PatternProvider => PATTERN_PROVIDER_ID,
            Self::FormationPlane => FORMATION_PLANE_ID,
            Self::StorageLevelEmitter => STORAGE_LEVEL_EMITTER_ID,
            Self::EnergyLevelEmitter => ENERGY_LEVEL_EMITTER_ID,
            Self::CraftingTerm => CRAFTING_TERM_ID,
            Self::WirelessCraftingTerm => WIRELESS_CRAFTING_TERM_ID,
            Self::PatternTerm => PATTERN_TERM_ID,
            Self::PatternAccessTerm => PATTERN_ACCESS_TERM_ID,
            Self::SetStockAmount => SET_STOCK_AMOUNT_ID,
            Self::CraftAmount => CRAFT_AMOUNT_ID,
            Self::CraftConfirm => CRAFT_CONFIRM_ID,
            Self::CraftingCpu => CRAFTING_CPU_ID,
            Self::CraftingStatus => CRAFTING_STATUS_ID,
            Self::NetworkStatus => NETWORK_STATUS_ID,
            Self::ControllerNetworkStatus => CONTROLLER_NETWORK_STATUS_ID,
        }
    }

    pub(super) fn has_player_inv(self) -> bool {
        !matches!(
            self,
            Self::SetStockAmount
                | Self::CraftAmount
                | Self::CraftConfirm
                | Self::CraftingCpu
                | Self::CraftingStatus
                | Self::NetworkStatus
                | Self::ControllerNetworkStatus
        )
    }

    pub(super) fn has_toolbox(self) -> bool {
        matches!(
            self,
            Self::CellWorkbench
                | Self::ImportBus
                | Self::ExportBus
                | Self::StorageBus
                | Self::Interface
                | Self::FormationPlane
                | Self::StorageLevelEmitter
                | Self::EnergyLevelEmitter
                | Self::CraftingTerm
                | Self::WirelessCraftingTerm
                | Self::PatternTerm
        )
    }

    /// Own slots added BEFORE player inventory (excluding optional 9-slot Toolbox).
    fn base_before_player(self) -> usize {
        match self {
            Self::CellWorkbench => 1 + 8 + 63,
            Self::ImportBus | Self::ExportBus | Self::StorageBus | Self::FormationPlane => 5 + 63,
            Self::Interface => 1,
            Self::PatternProvider => 0,
            Self::StorageLevelEmitter => 1 + 1,
            Self::EnergyLevelEmitter => 0,
            Self::CraftingTerm => 5,
            Self::WirelessCraftingTerm => 2 + 9 + 1,
            Self::PatternTerm => 5,
            Self::PatternAccessTerm => 0,
            Self::SetStockAmount | Self::CraftAmount => 1,
            Self::CraftConfirm
            | Self::CraftingCpu
            | Self::CraftingStatus
            | Self::NetworkStatus
            | Self::ControllerNetworkStatus => 0,
        }
    }

    /// Own slots added AFTER player inventory.
    fn after_player(self) -> usize {
        match self {
            Self::Interface => 18,
            Self::PatternProvider => 18,
            Self::CraftingTerm => 10,
            Self::PatternTerm => 124, // 9 craft + 1 out + 81 in + 27 out + 1 sc + 3 smithing + 2 pattern
            _ => 0,
        }
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::PatternTerm => (246.0, 240.0),
            Self::CellWorkbench
            | Self::ImportBus
            | Self::ExportBus
            | Self::StorageBus
            | Self::FormationPlane => (210.0, 256.0),
            Self::CraftingTerm | Self::WirelessCraftingTerm | Self::PatternAccessTerm => {
                (210.0, 222.0)
            }
            Self::Interface | Self::PatternProvider => (210.0, 200.0),
            Self::CraftConfirm
            | Self::CraftingCpu
            | Self::CraftingStatus
            | Self::NetworkStatus
            | Self::ControllerNetworkStatus => (220.0, 196.0),
            _ => (176.0, 166.0),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PatternGroupEntry {
    pub(super) id: i64,
    pub(super) size: i32,
    pub(super) name: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct NetworkGroupSummary {
    pub(super) missing_channel: bool,
    pub(super) idle_power: f64,
    pub(super) generation: f64,
    pub(super) count: i32,
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    pub(super) toolbox: bool,
    pub(super) toolbox_slot: Option<usize>,
    pub(super) held_slot: Option<usize>,
    pub(super) reporting_value: i64,
    pub(super) from_submenu: bool,
    pub(super) amount_input: String,
    pub(super) focused: bool,
    pub(super) plan_bytes: i64,
    pub(super) status_entries: usize,
    pub(super) pattern_groups: Vec<PatternGroupEntry>,
    pub(super) network_groups: Vec<NetworkGroupSummary>,
    pub(super) stored_power: f64,
    pub(super) max_power: f64,
    pub(super) link_connected: bool,
}

impl State {
    pub(super) fn open(
        variant: Variant,
        extra: &[u8],
        toolbox_slot: Option<usize>,
    ) -> Result<Self> {
        let mut reader = Reader::new(extra);
        let held_slot = if !extra.is_empty() {
            let class_key = reader.string(256)?;
            match class_key.as_str() {
                "appeng.menu.locator.BlockEntityLocator" => {
                    let _ = unpack_block_pos(reader.i64()?);
                }
                "appeng.menu.locator.PartLocator" => {
                    let _ = unpack_block_pos(reader.i64()?);
                    let _side = reader.varint()?;
                }
                "appeng.menu.locator.InventoryItemLocator" => {
                    let slot = reader.i32()?;
                    let _ = skip_block_hit_result(&mut reader)?;
                    let _ = slot;
                }
                "appeng.menu.locator.CuriosItemLocator" => {
                    let _ident = reader.string(256)?;
                    let _slot = reader.varint()?;
                    let _cosmetic = reader.bool()?;
                }
                other => {
                    return Err(Error::new(format!("unknown AE2 MenuLocator {other}")));
                }
            }
            let from_submenu = reader.bool()?;
            let mut reporting_value = 1;
            match variant {
                Variant::EnergyLevelEmitter => {
                    reporting_value = reader.varlong()?;
                }
                Variant::StorageLevelEmitter => {
                    if reader.bool()? {
                        let key_type = reader.varint()?;
                        match key_type {
                            0 => {
                                decode_slot_767(&mut reader)?;
                            }
                            1 => {
                                if reader.varint()? <= 0 {
                                    return Err(Error::new("empty fluid key"));
                                }
                                reader.varint()?;
                                horizon_protocol::item::skip_component_patch_767(&mut reader)?;
                            }
                            _ => return Err(Error::new("unknown AE2 key type")),
                        }
                        let _amt = reader.varlong()?;
                    }
                    reporting_value = reader.varlong()?;
                }
                _ => {}
            }
            if reader.remaining() != 0 {
                return Err(Error::new("trailing AE2 initial menu data"));
            }
            let held = inventory_locator_slot(extra);
            return Ok(Self {
                variant,
                toolbox: variant.has_toolbox() && toolbox_slot.is_some(),
                toolbox_slot,
                held_slot: held,
                reporting_value,
                from_submenu,
                amount_input: reporting_value.max(1).to_string(),
                focused: false,
                plan_bytes: 0,
                status_entries: 0,
                pattern_groups: Vec::new(),
                network_groups: Vec::new(),
                stored_power: 0.0,
                max_power: 0.0,
                link_connected: true,
            });
        } else {
            None
        };

        Ok(Self {
            variant,
            toolbox: variant.has_toolbox() && toolbox_slot.is_some(),
            toolbox_slot,
            held_slot,
            reporting_value: 1,
            from_submenu: false,
            amount_input: "1".into(),
            focused: false,
            plan_bytes: 0,
            status_entries: 0,
            pattern_groups: Vec::new(),
            network_groups: Vec::new(),
            stored_power: 0.0,
            max_power: 0.0,
            link_connected: true,
        })
    }

    pub(super) fn before_player(&self) -> usize {
        self.variant.base_before_player() + if self.toolbox { TOOLBOX_SLOTS } else { 0 }
    }

    pub(super) fn slot_count(&self) -> usize {
        self.before_player() + self.variant.after_player()
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.slot_count() + if self.variant.has_player_inv() { 36 } else { 0 }
    }

    pub(super) fn hides_inventory(&self) -> bool {
        !self.variant.has_player_inv()
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        let player = if self.variant.has_player_inv() { 36 } else { 0 };
        let fixed = self.variant.base_before_player() + self.variant.after_player() + player;
        match count.checked_sub(fixed)? {
            0 => self.toolbox = false,
            TOOLBOX_SLOTS if self.variant.has_toolbox() => self.toolbox = true,
            _ => return None,
        }
        Some(self.slot_count())
    }

    pub(super) fn slot_locked(&self, slot: usize) -> bool {
        let raw_slot = if slot == 504 { 40 } else { slot };
        self.held_slot == Some(raw_slot) || (self.toolbox && self.toolbox_slot == Some(raw_slot))
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        let before = self.before_player();
        if !self.variant.has_player_inv() {
            return (wire < before).then_some(300 + wire);
        }
        if wire < before {
            return Some(300 + wire);
        }
        if wire < before + 36 {
            // AEBaseMenu.createPlayerInventorySlots adds hotbar 0..8 first, then 9..35.
            return Some(wire - before);
        }
        let tail = wire - (before + 36);
        (tail < self.variant.after_player()).then_some(300 + before + tail)
    }

    pub(super) fn outgoing_slot(&self, internal: usize) -> Option<usize> {
        (0..self.wire_slot_count()).find(|&w| self.incoming_slot(w) == Some(internal))
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        let (_, height) = self.variant.size();
        if (0..36).contains(&slot) && self.variant.has_player_inv() {
            return match slot {
                0..=8 => Some((8.0 + slot as f32 * 18.0, height - 24.0)),
                9..=35 => {
                    let idx = slot - 9;
                    Some((
                        8.0 + (idx % 9) as f32 * 18.0,
                        height - 82.0 + (idx / 9) as f32 * 18.0,
                    ))
                }
                _ => None,
            };
        }
        let own = slot.checked_sub(300)?;
        if own >= self.slot_count() {
            return None;
        }
        if self.variant == Variant::CraftAmount || self.variant == Variant::SetStockAmount {
            return Some((34.0, 53.0));
        }
        Some((
            8.0 + (own % 9) as f32 * 18.0,
            18.0 + (own / 9) as f32 * 18.0,
        ))
    }

    pub(super) fn confirm_auto_craft_payload(
        amount: i32,
        craft_missing: bool,
        auto_start: bool,
    ) -> Click {
        let mut w = Writer::new();
        w.i32(amount);
        w.bool(craft_missing);
        w.bool(auto_start);
        Click::Send(CONFIRM_AUTO_CRAFT_CHANNEL, w.data)
    }

    pub(super) fn swap_slots_payload(slot_a: i32, slot_b: i32) -> Click {
        let mut w = Writer::new();
        w.i32(slot_a);
        w.i32(slot_b);
        Click::Send(SWAP_SLOTS_CHANNEL, w.data)
    }

    pub(super) fn quick_move_pattern_payload(
        container_id: i32,
        clicked_slot: i32,
        allowed: &[i64],
    ) -> Click {
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(clicked_slot);
        w.varint(allowed.len() as i32);
        for &id in allowed {
            w.varlong(id);
        }
        Click::Send(QUICK_MOVE_PATTERN_CHANNEL, w.data)
    }

    pub(super) fn action_buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::CellWorkbench => &[
                ("partition", "Partition"),
                ("clear", "Clear"),
                ("nextCopyMode", "CopyMode"),
            ],
            Variant::StorageBus => &[("partition", "Partition"), ("clear", "Clear")],
            Variant::CraftingTerm | Variant::WirelessCraftingTerm => &[("clearToPlayer", "Clear")],
            Variant::PatternTerm => &[
                ("encode", "Encode"),
                ("clear", "Clear"),
                ("cycleProcessingOutput", "CycleOut"),
            ],
            Variant::CraftConfirm => &[
                ("startJob", "Start"),
                ("cycleCpu", "CycleCPU"),
                ("replan", "Replan"),
                ("back", "Back"),
            ],
            Variant::CraftingCpu | Variant::CraftingStatus => &[
                ("cancelCrafting", "Cancel"),
                ("toggleScheduling", "SchedMode"),
            ],
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => {
                &[("export_grid", "Export")]
            }
            Variant::StorageLevelEmitter | Variant::EnergyLevelEmitter => {
                &[("setReportingValue", "Apply")]
            }
            Variant::SetStockAmount => &[("setStockAmount", "Confirm")],
            _ => &[],
        }
    }

    fn button_rect(&self, index: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 78.0, 20.0 + index as f32 * 18.0, 70.0, 15.0]
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8, container_id: i32) -> Click {
        if button != 0 {
            return Click::Ignored;
        }
        if matches!(
            self.variant,
            Variant::CraftAmount
                | Variant::SetStockAmount
                | Variant::StorageLevelEmitter
                | Variant::EnergyLevelEmitter
        ) && contains([34.0, 24.0, 108.0, 16.0], point)
        {
            self.focused = true;
            return Click::Consumed;
        }
        self.focused = false;
        let buttons = self.action_buttons();
        for (idx, &(action, _)) in buttons.iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                if self.variant == Variant::CraftAmount && action == "confirm" {
                    let amt = self.amount_input.parse::<i32>().unwrap_or(1).max(1);
                    return Self::confirm_auto_craft_payload(amt, false, false);
                }
                let json_arg = match action {
                    "setReportingValue" | "setStockAmount" => Some(self.amount_input.as_str()),
                    "cycleCpu" => Some("true"),
                    _ => None,
                };
                return gui_action_opt(container_id, action, json_arg);
            }
        }
        if self.variant == Variant::CraftAmount && contains([120.0, 53.0, 48.0, 16.0], point) {
            let amt = self.amount_input.parse::<i32>().unwrap_or(1).max(1);
            return Self::confirm_auto_craft_payload(amt, false, false);
        }
        Click::Ignored
    }

    pub(super) fn payload(
        &mut self,
        channel: &str,
        bytes: &[u8],
        mut decode_key: impl FnMut(i32, &mut Reader<'_>) -> Result<Key>,
    ) -> Result<bool> {
        match channel {
            CLEAR_PATTERN_ACCESS_CHANNEL => {
                if !bytes.is_empty() {
                    return Err(Error::new("trailing clear_pattern_access_terminal bytes"));
                }
                self.pattern_groups.clear();
                Ok(true)
            }
            PATTERN_ACCESS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let id = r.varlong()?;
                let full = r.bool()?;
                let mut size = 0;
                let mut name = String::new();
                if full {
                    size = r.varint()?;
                    let _sort_by = r.varlong()?;
                    if r.bool()? {
                        let _icon = decode_key(0, &mut r)?;
                    }
                    name = comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain();
                    let lines = r.count(r.remaining())?;
                    for _ in 0..lines {
                        let _ = r.nbt()?;
                    }
                }
                let slot_count = r.count(r.remaining())?;
                for _ in 0..slot_count {
                    let _slot = r.i16()?;
                    decode_slot_767(&mut r)?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing pattern_access_terminal bytes"));
                }
                if full {
                    if let Some(existing) = self.pattern_groups.iter_mut().find(|g| g.id == id) {
                        existing.size = size;
                        existing.name = name;
                    } else {
                        self.pattern_groups
                            .push(PatternGroupEntry { id, size, name });
                    }
                }
                Ok(true)
            }
            CRAFT_CONFIRM_PLAN_CHANNEL => {
                let mut r = Reader::new(bytes);
                self.plan_bytes = r.varlong()?;
                let _limited = r.bool()?;
                let entries = r.count(r.remaining())?;
                for _ in 0..entries {
                    let kind = r.varint()?;
                    let _what = decode_key(kind, &mut r)?;
                    let _missing = r.varlong()?;
                    let _stored = r.varlong()?;
                    let _craft = r.varlong()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing craft_confirm_plan bytes"));
                }
                Ok(true)
            }
            CRAFTING_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let _container_id = r.i32()?;
                let _full = r.bool()?;
                let _elapsed = r.varlong()?;
                let _total_items = r.varlong()?;
                let _remaining_items = r.varlong()?;
                let entries = r.count(r.remaining())?;
                self.status_entries = entries;
                for _ in 0..entries {
                    let _serial = r.varlong()?;
                    let _active = r.varlong()?;
                    let _stored = r.varlong()?;
                    let _pending = r.varlong()?;
                    if r.bool()? {
                        let kind = r.varint()?;
                        let _what = decode_key(kind, &mut r)?;
                    }
                }
                let _suspended = r.bool()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing crafting_status bytes"));
                }
                Ok(true)
            }
            CRAFTING_JOB_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let _job_id = r.uuid()?;
                let _status = r.varint()?;
                let kind = r.varint()?;
                let _what = decode_key(kind, &mut r)?;
                let _requested = r.i64()?;
                let _remaining = r.i64()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing crafting_job_status bytes"));
                }
                Ok(true)
            }
            NETWORK_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let _average_power_injection = r.f64()?;
                let _power_usage = r.f64()?;
                self.stored_power = r.f64()?;
                self.max_power = r.f64()?;
                let _channel_power = r.f64()?;
                let _channels_used = r.varint()?;
                let groups = r.count(r.remaining())?;
                self.network_groups.clear();
                for _ in 0..groups {
                    let _display = decode_key(0, &mut r)?;
                    let missing_channel = r.bool()?;
                    let idle_power = r.f64()?;
                    let generation = r.f64()?;
                    let count = r.varint()?;
                    self.network_groups.push(NetworkGroupSummary {
                        missing_channel,
                        idle_power,
                        generation,
                        count,
                    });
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing network_status bytes"));
                }
                Ok(true)
            }
            AE2_LINK_STATUS => {
                let mut r = Reader::new(bytes);
                self.link_connected = r.bool()?;
                if r.bool()? {
                    let _ = r.nbt()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing link status bytes"));
                }
                Ok(true)
            }
            AE2_CONFIG_VALUE => {
                let mut r = Reader::new(bytes);
                let _name = r.string(32767)?;
                let _val = r.string(32767)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing config value bytes"));
                }
                Ok(true)
            }
            "ae2:" => {
                let mut r = Reader::new(bytes);
                let _window = r.varint()?;
                let len = r.count(bytes.len())?;
                let _fields = r.bytes(len)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ae2 gui sync bytes"));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn key(&mut self, key: KeyCode, container_id: i32) -> Click {
        if !self.focused {
            return Click::Ignored;
        }
        match key {
            KeyCode::Backspace => {
                self.amount_input.pop();
                Click::Consumed
            }
            KeyCode::Enter => {
                self.focused = false;
                if self.variant == Variant::CraftAmount {
                    let amt = self.amount_input.parse::<i32>().unwrap_or(1).max(1);
                    Self::confirm_auto_craft_payload(amt, false, false)
                } else if self.variant == Variant::SetStockAmount {
                    gui_action_opt(container_id, "setStockAmount", Some(&self.amount_input))
                } else if matches!(
                    self.variant,
                    Variant::StorageLevelEmitter | Variant::EnergyLevelEmitter
                ) {
                    gui_action_opt(container_id, "setReportingValue", Some(&self.amount_input))
                } else {
                    Click::Consumed
                }
            }
            KeyCode::Escape => {
                self.focused = false;
                Click::Ignored
            }
            _ => Click::Consumed,
        }
    }

    pub(super) fn push_text(&mut self, text: &str) {
        for ch in text.chars().filter(|c| c.is_ascii_digit()) {
            if self.amount_input.len() < 10 {
                self.amount_input.push(ch);
            }
        }
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        self.action_buttons()
            .iter()
            .enumerate()
            .map(|(idx, (action, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{action}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: true,
                }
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
        for (idx, (_, label)) in self.action_buttons().iter().enumerate() {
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

fn gui_action_opt(window: i32, name: &str, json_arg: Option<&str>) -> Click {
    let mut writer = Writer::new();
    writer.varint(window);
    writer.string(name);
    writer.bool(json_arg.is_some());
    if let Some(json_arg) = json_arg {
        writer.string(json_arg);
    }
    Click::Send("ae2:gui_action", writer.data)
}

fn skip_block_hit_result(reader: &mut Reader<'_>) -> Result<()> {
    if !reader.bool()? {
        return Ok(());
    }
    let _hit_pos = unpack_block_pos(reader.i64()?);
    let _dir = reader.varint()?;
    let _lx = reader.f32()?;
    let _ly = reader.f32()?;
    let _lz = reader.f32()?;
    let _inside = reader.bool()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;
    use horizon_world::nbt::Tag;

    fn block_locator() -> Vec<u8> {
        let mut w = Writer::new();
        w.string("appeng.menu.locator.BlockEntityLocator");
        w.i64(pack_block_pos([1, 64, -2]));
        w.bool(false);
        w.data
    }

    #[test]
    fn opens_all_twenty_ae2_extra_variants_and_maps_slots() {
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            assert_eq!(v.id(), id);
            let extra = match v {
                Variant::EnergyLevelEmitter => {
                    let mut w = Writer::new();
                    w.bytes(&block_locator());
                    w.varlong(1024);
                    w.data
                }
                Variant::StorageLevelEmitter => {
                    let mut w = Writer::new();
                    w.bytes(&block_locator());
                    w.bool(true);
                    w.varint(0);
                    w.varint(0); // empty slot
                    w.varlong(64); // stored amt
                    w.varlong(128); // reporting value
                    w.data
                }
                _ => block_locator(),
            };
            let mut st = State::open(v, &extra, Some(2)).unwrap();
            let own = st.before_player();
            if v.has_player_inv() {
                assert_eq!(st.incoming_slot(own), Some(9));
                assert_eq!(st.outgoing_slot(35), Some(own + 35));
            }
            if v.has_toolbox() {
                let with_tb = st.wire_slot_count();
                assert_eq!(st.sync_contents_count(with_tb), Some(own + TOOLBOX_SLOTS));
                assert!(st.toolbox);
            }
            assert!(st.slot_count() <= 200);
            let _ = st.nodes((10.0, 20.0));
        }
    }

    #[test]
    fn handles_ae2_extra_actions_and_s2c_payloads() {
        let mut w = Writer::new();
        w.string("appeng.menu.locator.InventoryItemLocator");
        w.i32(3);
        w.bool(false);
        w.bool(false);
        let mut st = State::open(Variant::WirelessCraftingTerm, &w.data, None).unwrap();
        assert!(st.slot_locked(3));
        assert!(!st.slot_locked(4));

        let Click::Send(ch, bytes) = State::confirm_auto_craft_payload(32, true, false) else {
            panic!("expected confirm_auto_craft");
        };
        assert_eq!(ch, CONFIRM_AUTO_CRAFT_CHANNEL);
        assert!(!bytes.is_empty());

        let Click::Send(ch, _) = State::swap_slots_payload(1, 2) else {
            panic!("expected swap_slots");
        };
        assert_eq!(ch, SWAP_SLOTS_CHANNEL);

        let Click::Send(ch, _) = State::quick_move_pattern_payload(7, 0, &[10, 20]) else {
            panic!("expected quick_move_pattern");
        };
        assert_eq!(ch, QUICK_MOVE_PATTERN_CHANNEL);

        // Pattern access terminal S->C
        let mut pa = Writer::new();
        pa.varlong(99);
        pa.bool(true);
        pa.varint(9);
        pa.varlong(0);
        pa.bool(false);
        pa.nbt(&Tag::String("Assembler".into()));
        pa.varint(0);
        pa.varint(1);
        pa.i16(0);
        pa.varint(0);
        assert!(
            st.payload(PATTERN_ACCESS_CHANNEL, &pa.data, |_, _| Ok(Key {
                label: "x".into(),
                amount: 1
            }))
            .unwrap()
        );
        assert_eq!(st.pattern_groups.len(), 1);
        assert!(
            st.payload(CLEAR_PATTERN_ACCESS_CHANNEL, &[], |_, _| unreachable!())
                .unwrap()
        );
        assert!(st.pattern_groups.is_empty());

        // CraftingStatus with trailing suspended bool
        let mut cs = Writer::new();
        cs.i32(4);
        cs.bool(true);
        cs.varlong(10);
        cs.varlong(5);
        cs.varlong(2);
        cs.varint(1);
        cs.varlong(1);
        cs.varlong(1);
        cs.varlong(0);
        cs.varlong(0);
        cs.bool(false);
        cs.bool(true); // suspended
        assert!(
            st.payload(CRAFTING_STATUS_CHANNEL, &cs.data, |_, _| unreachable!())
                .unwrap()
        );
        assert_eq!(st.status_entries, 1);

        // NetworkStatus with channel_power field
        let mut ns = Writer::new();
        ns.f64(10.0);
        ns.f64(2.0);
        ns.f64(500.0);
        ns.f64(1000.0);
        ns.f64(1.5);
        ns.varint(3);
        ns.varint(1);
        ns.varint(0);
        ns.bool(false);
        ns.f64(0.5);
        ns.f64(0.0);
        ns.varint(4);
        assert!(
            st.payload(NETWORK_STATUS_CHANNEL, &ns.data, |_, _| Ok(Key {
                label: "k".into(),
                amount: 1
            }))
            .unwrap()
        );
        assert_eq!(st.network_groups.len(), 1);

        // GuiDataSyncPacket ("ae2:")
        let mut gs = Writer::new();
        gs.varint(4);
        gs.byte_array(&[0xff, 0xff]);
        assert!(st.payload("ae2:", &gs.data, |_, _| unreachable!()).unwrap());

        // Truncated/trailing rejection
        assert!(
            st.payload(
                CRAFTING_STATUS_CHANNEL,
                &cs.data[..cs.data.len() - 1],
                |_, _| unreachable!()
            )
            .is_err()
        );
        assert!(
            st.payload(CLEAR_PATTERN_ACCESS_CHANNEL, &[1], |_, _| unreachable!())
                .is_err()
        );
    }
}
