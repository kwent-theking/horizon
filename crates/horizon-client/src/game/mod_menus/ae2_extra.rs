//! Remaining Applied Energistics 2 menus: bus/interface/pattern configuration,
//! pattern encoding & access terminals, autocrafting flow, and network status.

use super::ae2::{self, Click, Key, inventory_locator_slot};
use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    scoreboard::{comp_text, tag_to_json},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::{Stack, decode_slot_767},
};
use std::collections::BTreeMap;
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
const AMOUNT_FIELD: [f32; 4] = [8.0, 42.0, 88.0, 16.0];
const CRAFT_AMOUNT_BACK: [f32; 4] = [152.0, -5.0, 20.0, 20.0];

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
            Self::PatternTerm => (414.0, 296.0),
            Self::CellWorkbench => (176.0, 253.0),
            Self::ImportBus | Self::ExportBus | Self::StorageBus | Self::FormationPlane => {
                (210.0, 256.0)
            }
            Self::CraftingTerm | Self::WirelessCraftingTerm => (258.0, 222.0),
            Self::PatternAccessTerm => (210.0, 222.0),
            Self::CraftAmount => (176.0, 107.0),
            Self::Interface => (176.0, 207.0),
            Self::PatternProvider => (176.0, 215.0),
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
    sort_by: i64,
    icon: Option<Key>,
    tooltip: Vec<String>,
    slots: Vec<Option<Stack>>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct NetworkGroupSummary {
    display: Option<Key>,
    pub(super) missing_channel: bool,
    pub(super) idle_power: f64,
    pub(super) generation: f64,
    pub(super) count: i32,
}

#[derive(Default)]
struct Details {
    plan: Vec<PlanEntry>,
    plan_received: bool,
    craft_missing: bool,
    auto_start: bool,
    show_cpu_items: bool,
    limited: bool,
    crafting: BTreeMap<i64, CraftingEntry>,
    crafting_order: Vec<i64>,
    elapsed: i64,
    remaining: i64,
    total: i64,
    suspended: bool,
    cpus: Vec<CpuEntry>,
    selected_cpu: i32,
    cpu_bytes: i64,
    coprocessors: i32,
    cpu_name: Option<String>,
    no_cpu: bool,
    submit_error: Option<String>,
    scheduling: i16,
    cant_store: bool,
    power_in: f64,
    power_usage: f64,
    channel_power: f64,
    channels: i32,
    jobs: BTreeMap<u128, (i32, Key, i64, i64)>,
    settings: BTreeMap<String, String>,
    offset: usize,
    pattern_group: usize,
    pattern_offset: usize,
    machine_fields: BTreeMap<i16, i16>,
    key_types: BTreeMap<i32, bool>,
    connected_to: Option<String>,
    unlock_stack: Option<(Key, i64)>,
    stonecutting_recipes: Vec<String>,
    max_stock: Option<i32>,
}
struct PlanEntry {
    key: Key,
    missing: i64,
    stored: i64,
    craft: i64,
}
struct CraftingEntry {
    key: Option<Key>,
    active: i64,
    stored: i64,
    pending: i64,
}
struct CpuEntry {
    serial: i32,
    storage: i64,
    coprocessors: i32,
    name: Option<String>,
    mode: i32,
    job: Option<(Key, i64)>,
    progress: f32,
    elapsed: i64,
}

pub(super) struct State {
    pub(super) variant: Variant,
    pub(super) terminal: Option<ae2::State>,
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
    details: Details,
}

impl State {
    pub(super) fn open(
        variant: Variant,
        extra: &[u8],
        toolbox_slot: Option<usize>,
    ) -> Result<Self> {
        let terminal = match variant {
            Variant::CraftingTerm | Variant::PatternTerm => Some(ae2::State::embedded(
                ae2::Variant::Wired,
                variant == Variant::PatternTerm,
            )),
            Variant::WirelessCraftingTerm => {
                Some(ae2::State::embedded(ae2::Variant::Wireless, false))
            }
            _ => None,
        };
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
                    reader.i32()?;
                    skip_block_hit_result(&mut reader)?;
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
                terminal,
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
                details: Details {
                    no_cpu: true,
                    ..Details::default()
                },
            });
        } else {
            None
        };

        Ok(Self {
            variant,
            terminal,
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
            details: Details {
                no_cpu: true,
                ..Details::default()
            },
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
        (self.variant == Variant::CraftAmount && slot == 300)
            || self.held_slot == Some(raw_slot)
            || (self.toolbox && self.toolbox_slot == Some(raw_slot))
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
            let bottom = if matches!(
                self.variant,
                Variant::CellWorkbench | Variant::Interface | Variant::PatternProvider
            ) {
                26.0
            } else {
                24.0
            };
            return match slot {
                0..=8 => Some((8.0 + slot as f32 * 18.0, height - bottom)),
                9..=35 => {
                    let idx = slot - 9;
                    Some((
                        8.0 + (idx % 9) as f32 * 18.0,
                        height - bottom - 58.0 + (idx / 9) as f32 * 18.0,
                    ))
                }
                _ => None,
            };
        }
        let own = slot.checked_sub(300)?;
        if own >= self.slot_count() {
            return None;
        }
        match self.variant {
            Variant::CellWorkbench if own < self.variant.base_before_player() => {
                return Some(match own {
                    0 => (152.0, 8.0),
                    1..=8 => (175.0, 6.0 + (own - 1) as f32 * 18.0),
                    _ => {
                        let config = own - 9;
                        (8.0 + (config % 9) as f32 * 18.0, 29.0 + (config / 9) as f32 * 18.0)
                    }
                });
            }
            Variant::Interface if own == 0 => return Some((175.0, 6.0)),
            Variant::CellWorkbench | Variant::Interface if own < self.before_player() => {
                let toolbox = own - self.variant.base_before_player();
                return Some((
                    175.0 + (toolbox % 3) as f32 * 18.0,
                    height - 84.0 + (toolbox / 3) as f32 * 18.0,
                ));
            }
            Variant::Interface | Variant::PatternProvider => {
                let index = own - self.before_player();
                let ys = if self.variant == Variant::Interface {
                    [53.0, 71.0]
                } else {
                    [45.0, 97.0]
                };
                return Some((8.0 + (index % 9) as f32 * 18.0, ys[index / 9]));
            }
            _ => {}
        }
        if self.variant == Variant::PatternTerm && own >= self.before_player() {
            let tail = own - self.before_player();
            let mode = self.terminal.as_ref().map_or(0, |t| t.encoding_mode);
            let visible = match tail {
                0..=9 => mode == 0,
                10..=117 => mode == 1,
                118 => mode == 3,
                119..=121 => mode == 2,
                122..=123 => true,
                _ => false,
            };
            if !visible {
                return Some((-10000.0, -10000.0));
            }
            return Some(match tail {
                0..=8 => (
                    8.0 + (tail % 3) as f32 * 18.0,
                    66.0 + (tail / 3) as f32 * 18.0,
                ),
                9 => (80.0, 84.0),
                10..=117 => {
                    let i = tail - 10;
                    (8.0 + (i % 18) as f32 * 18.0, 66.0 + (i / 18) as f32 * 18.0)
                }
                118 => (8.0, 84.0),
                119..=121 => (8.0 + (tail - 119) as f32 * 36.0, 84.0),
                122 => (350.0, 160.0),
                _ => (386.0, 160.0),
            });
        }
        if self.variant == Variant::CraftAmount {
            return Some((23.0, 53.0));
        }
        if self.variant == Variant::SetStockAmount {
            return Some((34.0, 70.0));
        }
        let (columns, top) = match self.variant {
            Variant::PatternTerm => (18, 62.0),
            Variant::CraftingTerm | Variant::WirelessCraftingTerm => (9, 62.0),
            Variant::StorageLevelEmitter | Variant::EnergyLevelEmitter => (9, 62.0),
            _ => (9, 18.0),
        };
        Some((
            8.0 + (own % columns) as f32 * 18.0,
            top + (own / columns) as f32 * 18.0,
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
            Variant::PatternAccessTerm => &[
                ("providers", "Providers"),
                ("previous", "Previous"),
                ("next", "Next"),
            ],
            Variant::CraftingCpu if self.details.suspended => {
                &[("cancelCrafting", "Cancel"), ("toggleScheduling", "Resume")]
            }
            Variant::CraftingCpu => &[
                ("cancelCrafting", "Cancel"),
                ("toggleScheduling", "Suspend"),
            ],
            Variant::CraftingStatus if self.details.suspended => &[
                ("cancelCrafting", "Cancel"),
                ("toggleScheduling", "Resume"),
                ("showDetails", "Items/CPUs"),
            ],
            Variant::CraftingStatus => &[
                ("cancelCrafting", "Cancel"),
                ("toggleScheduling", "Suspend"),
                ("showDetails", "Items/CPUs"),
            ],
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => {
                &[("export_grid", "Export")]
            }
            Variant::StorageLevelEmitter | Variant::EnergyLevelEmitter => {
                &[("setReportingValue", "Apply")]
            }
            Variant::CraftAmount if self.details.auto_start => &[
                ("confirm", "Start"),
                ("missing", "Missing"),
                ("autoStart", "Auto start"),
                ("returnToParent", "Back"),
            ],
            Variant::CraftAmount => &[
                ("confirm", "Next"),
                ("missing", "Missing"),
                ("autoStart", "Auto start"),
                ("returnToParent", "Back"),
            ],
            Variant::SetStockAmount => &[("setStockAmount", "Set"), ("returnToParent", "Back")],
            _ => &[],
        }
    }

    fn button_rect(&self, index: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        if self.variant == Variant::CraftAmount {
            match self.action_buttons()[index].0 {
                "confirm" => [120.0, 51.0, 38.0, 20.0],
                "returnToParent" => CRAFT_AMOUNT_BACK,
                "missing" => [20.0, 80.0, 58.0, 15.0],
                _ => [84.0, 80.0, 74.0, 15.0],
            }
        } else if self.variant == Variant::PatternAccessTerm {
            [174.0, 20.0 + index as f32 * 18.0, 34.0, 15.0]
        } else if self.variant == Variant::CellWorkbench {
            [201.0, 18.0 + index as f32 * 18.0, 88.0, 15.0]
        } else {
            [w - 78.0, 20.0 + index as f32 * 18.0, 70.0, 15.0]
        }
    }

    pub(super) fn contains_extension(&self, point: (f32, f32)) -> bool {
        (self.variant == Variant::CraftAmount && contains(CRAFT_AMOUNT_BACK, point))
            || self
                .configuration_controls()
                .iter()
                .any(|(_, _, rect)| contains(*rect, point))
    }

    pub(super) fn stonecutting_input_slot(&self) -> Option<usize> {
        let stonecutting = self
            .terminal
            .as_ref()
            .is_some_and(|terminal| terminal.encoding_mode == 3);
        (self.variant == Variant::PatternTerm && stonecutting).then(|| self.before_player() + 118)
    }

    pub(super) fn set_stonecutting_recipes(&mut self, recipes: Vec<String>) {
        if self.variant == Variant::PatternTerm {
            self.details.stonecutting_recipes = recipes.into_iter().take(65536).collect();
        }
    }

    fn configuration_controls(&self) -> Vec<(&'static str, String, [f32; 4])> {
        let mut controls = Vec::new();
        if self.variant == Variant::PatternTerm {
            let terminal = self.terminal.as_ref().unwrap();
            controls.push((
                "setMode",
                ["CRAFTING", "PROCESSING", "SMITHING_TABLE", "STONECUTTING"]
                    [terminal.encoding_mode as usize]
                    .to_string(),
            ));
            controls.push((
                "setSubstitution",
                format!("Substitute: {}", terminal.substitute),
            ));
            controls.push((
                "setFluidSubstitution",
                format!("Fluids: {}", terminal.substitute_fluids),
            ));
            if terminal.encoding_mode == 3 {
                controls.push((
                    "setStonecuttingRecipeId",
                    terminal
                        .stonecutting_recipe
                        .clone()
                        .unwrap_or_else(|| "Choose recipe".into()),
                ));
            }
        } else {
            for &(id, setting) in machine_settings(self.variant) {
                let value = self
                    .details
                    .machine_fields
                    .get(&id)
                    .map_or("Waiting".into(), |v| machine_setting_label(setting, *v));
                controls.push((setting, format!("{}: {value}", setting.replace('_', " "))));
            }
            for (kind, enabled) in &self.details.key_types {
                controls.push((
                    "keytype",
                    format!(
                        "Type {kind}: {}",
                        if *enabled { "enabled" } else { "disabled" }
                    ),
                ));
            }
            if self.variant == Variant::Interface {
                for (i, id) in [
                    "amount1", "amount2", "amount3", "amount4", "amount5", "amount6", "amount7",
                    "amount8", "amount9",
                ]
                .into_iter()
                .enumerate()
                {
                    controls.push((id, format!("Set amount {}", i + 1)));
                }
            }
        }
        controls
            .into_iter()
            .enumerate()
            .map(|(i, (id, label))| {
                (
                    id,
                    label,
                    [
                        match self.variant {
                            Variant::CellWorkbench | Variant::Interface => 201.0,
                            _ => self.variant.size().0 + 8.0,
                        },
                        match self.variant {
                            Variant::CellWorkbench => 78.0,
                            _ => 18.0,
                        } + i as f32 * 19.0,
                        match self.variant {
                            Variant::CellWorkbench | Variant::Interface | Variant::PatternProvider => {
                                88.0
                            }
                            _ => 152.0,
                        },
                        17.0,
                    ],
                )
            })
            .collect()
    }

    /// `NumberEntryWidget.getIntValue`: the entered whole number when it lies inside the widget's
    /// bounds, otherwise nothing. A leading `=` is not part of the number.
    fn entered_amount(&self, min: i64, max: i64) -> Option<i32> {
        let digits = self
            .amount_input
            .strip_prefix('=')
            .unwrap_or(self.amount_input.as_str());
        let value = digits.parse::<i64>().ok()?;
        (min..=max.min(i64::from(i32::MAX)))
            .contains(&value)
            .then_some(value as i32)
    }

    /// `CraftAmountScreen.confirm`: at least one, and `=` asks only for the missing amount.
    fn craft_amount_action(&self) -> Click {
        match self.entered_amount(1, i64::from(i32::MAX)) {
            Some(amount) => Self::confirm_auto_craft_payload(
                amount,
                self.amount_input.starts_with('=') || self.details.craft_missing,
                self.details.auto_start,
            ),
            None => Click::Consumed,
        }
    }

    /// `SetStockAmountScreen.confirm`: zero clears the slot, the synced limit caps the amount.
    fn stock_amount_action(&self, container_id: i32) -> Click {
        let max = self
            .details
            .max_stock
            .filter(|max| *max >= 0)
            .map_or(i64::from(i32::MAX), i64::from);
        match self.entered_amount(0, max) {
            Some(amount) => {
                gui_action_opt(container_id, "setStockAmount", Some(&amount.to_string()))
            }
            None => Click::Consumed,
        }
    }

    fn crafting_rows(&self) -> impl Iterator<Item = &CraftingEntry> + '_ {
        self.details
            .crafting_order
            .iter()
            .filter_map(|serial| self.details.crafting.get(serial))
    }

    fn amount_rect(&self) -> [f32; 4] {
        if self.variant == Variant::CraftAmount {
            [48.0, 55.0, 66.0, 12.0]
        } else {
            AMOUNT_FIELD
        }
    }

    fn has_amount_field(&self) -> bool {
        matches!(
            self.variant,
            Variant::CraftAmount
                | Variant::SetStockAmount
                | Variant::StorageLevelEmitter
                | Variant::EnergyLevelEmitter
        )
    }

    pub(super) fn pattern_click(
        &self,
        point: (f32, f32),
        button: u8,
        shift: bool,
        _control: bool,
        _container_id: i32,
    ) -> Click {
        if self.variant != Variant::PatternAccessTerm || !contains([8.0, 36.0, 162.0, 90.0], point)
        {
            return Click::Ignored;
        }
        if !self.link_connected {
            return Click::Consumed;
        }
        let Some(group) = self.pattern_groups.get(self.details.pattern_group) else {
            return Click::Consumed;
        };
        let slot = self.details.pattern_offset * 9
            + ((point.1 - 36.0) / 18.0) as usize * 9
            + ((point.0 - 8.0) / 18.0) as usize;
        if slot >= group.slots.len() {
            return Click::Consumed;
        }
        let action = match (button, shift) {
            (0, false) => 0,
            (1, false) => 1,
            (0, true) => 3,
            (1, true) => 15,
            (2, _) => 2,
            _ => return Click::Consumed,
        };
        let mut w = Writer::new();
        w.varint(action);
        w.i32(slot as i32);
        w.i64(group.id);
        w.varint(0);
        Click::Send("ae2:inventory_action", w.data)
    }
    pub(super) fn quick_move_player_pattern(&self, container_id: i32, wire_slot: i32) -> Click {
        let Some(group) = self.pattern_groups.get(self.details.pattern_group) else {
            return Click::Consumed;
        };
        Self::quick_move_pattern_payload(container_id, wire_slot, &[group.id])
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8, container_id: i32) -> Click {
        for (action, _, rect) in self.configuration_controls() {
            if button <= 1 && contains(rect, point) {
                if action == "keytype" {
                    let index =
                        ((rect[1] - 18.0) / 19.0) as usize - machine_settings(self.variant).len();
                    let Some((&kind, &enabled)) = self.details.key_types.iter().nth(index) else {
                        return Click::Consumed;
                    };
                    let mut w = Writer::new();
                    w.varint(kind);
                    w.bool(!enabled);
                    return Click::Send("ae2:select_key_type", w.data);
                }
                if self.variant == Variant::Interface
                    && let Some(index) = action
                        .strip_prefix("amount")
                        .and_then(|n| n.parse::<usize>().ok())
                {
                    return gui_action_opt(
                        container_id,
                        "setAmount",
                        Some(&(index - 1).to_string()),
                    );
                }
                if self.variant == Variant::PatternTerm {
                    let terminal = self.terminal.as_ref().unwrap();
                    let argument = match action {
                        "setMode" => {
                            let next =
                                (terminal.encoding_mode + if button == 0 { 1 } else { 3 }) % 4;
                            format!(
                                "\"{}\"",
                                ["CRAFTING", "PROCESSING", "SMITHING_TABLE", "STONECUTTING"]
                                    [next as usize]
                            )
                        }
                        "setSubstitution" => (!terminal.substitute).to_string(),
                        "setFluidSubstitution" => (!terminal.substitute_fluids).to_string(),
                        "setStonecuttingRecipeId" => {
                            let recipes = &self.details.stonecutting_recipes;
                            if recipes.is_empty() {
                                return Click::Consumed;
                            }
                            let current = terminal
                                .stonecutting_recipe
                                .as_ref()
                                .and_then(|id| recipes.iter().position(|r| r == id));
                            let next = current.map_or(0, |i| {
                                (i + if button == 0 { 1 } else { recipes.len() - 1 })
                                    % recipes.len()
                            });
                            serde_json::to_string(&recipes[next]).unwrap_or_default()
                        }
                        _ => return Click::Consumed,
                    };
                    return gui_action_opt(container_id, action, Some(&argument));
                }
                if self.variant == Variant::CellWorkbench && action == "fuzzy_mode" {
                    let old = self.details.machine_fields.get(&1).copied().unwrap_or(0);
                    if !(0..=4).contains(&old) {
                        return Click::Consumed;
                    }
                    let next = (old + if button == 0 { 1 } else { 4 }) % 5;
                    let values = [
                        "IGNORE_ALL",
                        "PERCENT_99",
                        "PERCENT_75",
                        "PERCENT_50",
                        "PERCENT_25",
                    ];
                    return gui_action_opt(
                        container_id,
                        "setFuzzyMode",
                        Some(&format!("\"{}\"", values[next as usize])),
                    );
                }
                let mut w = Writer::new();
                w.string(action);
                w.bool(button == 1);
                return Click::Send("ae2:config_button", w.data);
            }
        }
        if self.variant == Variant::PatternAccessTerm {
            if point.1 >= 36.0 && point.1 < 126.0 && point.0 >= 8.0 && point.0 < 170.0 {
                if let Some(group) = self.pattern_groups.get(self.details.pattern_group) {
                    let slot = self.details.pattern_offset * 9
                        + ((point.1 - 36.0) / 18.0) as usize * 9
                        + ((point.0 - 8.0) / 18.0) as usize;
                    if slot < group.slots.len() {
                        let mut w = Writer::new();
                        w.varint(match button {
                            0 => 0,
                            1 => 1,
                            2 => 2,
                            _ => return Click::Consumed,
                        });
                        w.i32(slot as i32);
                        w.i64(group.id);
                        w.varint(0);
                        return Click::Send("ae2:inventory_action", w.data);
                    }
                }
                return Click::Consumed;
            }
            if button == 0 && contains([8.0, 18.0, 162.0, 15.0], point) {
                if !self.pattern_groups.is_empty() {
                    self.details.pattern_group =
                        (self.details.pattern_group + 1) % self.pattern_groups.len();
                    self.details.pattern_offset = 0;
                }
                return Click::Consumed;
            }
        }
        if button != 0 {
            return Click::Ignored;
        }
        if self.variant == Variant::CraftingStatus && !self.details.show_cpu_items {
            let index = self.details.offset + ((point.1 - 64.0) / 20.0).max(0.0) as usize;
            if contains([8.0, 64.0, 126.0, 100.0], point)
                && let Some(cpu) = self.details.cpus.get(index)
            {
                return gui_action_opt(container_id, "selectCpu", Some(&cpu.serial.to_string()));
            }
        }
        if self.has_amount_field() && contains(self.amount_rect(), point) {
            self.focused = true;
            return Click::Consumed;
        }
        self.focused = false;
        let buttons = self.action_buttons();
        for (idx, &(action, _)) in buttons.iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                if action == "startJob"
                    && (!self.details.plan_received || self.details.limited || self.details.no_cpu)
                {
                    return Click::Consumed;
                }
                if matches!(action, "cancelCrafting" | "toggleScheduling")
                    && self.details.crafting.is_empty()
                {
                    return Click::Consumed;
                }
                if action == "returnToParent" {
                    let mut w = Writer::new();
                    w.bool(false);
                    return Click::Send("ae2:switch_guis", w.data);
                }
                if action == "setStockAmount" {
                    return self.stock_amount_action(container_id);
                }
                if action == "showDetails" {
                    self.details.show_cpu_items = !self.details.show_cpu_items;
                    self.details.offset = 0;
                    return Click::Consumed;
                }
                if action == "missing" {
                    self.details.craft_missing = !self.details.craft_missing;
                    return Click::Consumed;
                }
                if action == "autoStart" {
                    self.details.auto_start = !self.details.auto_start;
                    return Click::Consumed;
                }
                if action == "previous" || action == "next" {
                    let max = self
                        .pattern_groups
                        .get(self.details.pattern_group)
                        .map_or(0, |g| g.slots.len().div_ceil(9).saturating_sub(5));
                    self.details.pattern_offset = if action == "next" {
                        (self.details.pattern_offset + 5).min(max)
                    } else {
                        self.details.pattern_offset.saturating_sub(5)
                    };
                    return Click::Consumed;
                }
                if action == "providers" {
                    let current = self
                        .details
                        .settings
                        .get("show_pattern_providers")
                        .map(String::as_str)
                        .unwrap_or("VISIBLE");
                    let next = match current {
                        "VISIBLE" => "NOT_FULL",
                        "NOT_FULL" => "ALL",
                        _ => "VISIBLE",
                    };
                    let mut w = Writer::new();
                    w.string("show_pattern_providers");
                    w.string(next);
                    return Click::Send(AE2_CONFIG_VALUE, w.data);
                }
                if self.variant == Variant::CraftAmount && action == "confirm" {
                    return self.craft_amount_action();
                }
                let json_arg = match action {
                    "setReportingValue" => Some(self.amount_input.as_str()),
                    "cycleCpu" => Some("true"),
                    _ => None,
                };
                return gui_action_opt(container_id, action, json_arg);
            }
        }
        Click::Ignored
    }

    pub(super) fn payload(
        &mut self,
        window: i32,
        channel: &str,
        bytes: &[u8],
        mut decode_key: impl FnMut(i32, &mut Reader<'_>) -> Result<Key>,
    ) -> Result<bool> {
        if let Some(terminal) = self.terminal.as_mut()
            && terminal.apply_payload(window, channel, bytes, &mut decode_key)?
        {
            return Ok(true);
        }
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
                let mut group = if full {
                    let size = r.varint()?;
                    if !(0..=128).contains(&size) {
                        return Err(Error::new("invalid pattern inventory size"));
                    }
                    let sort_by = r.varlong()?;
                    let icon = if r.bool()? {
                        Some(decode_key(0, &mut r)?)
                    } else {
                        None
                    };
                    let name = read_component(&mut r)?;
                    let count = r.count(128)?;
                    let mut tooltip = Vec::with_capacity(count);
                    for _ in 0..count {
                        tooltip.push(read_component(&mut r)?);
                    }
                    Some(PatternGroupEntry {
                        id,
                        size,
                        name,
                        sort_by,
                        icon,
                        tooltip,
                        slots: vec![None; size as usize],
                    })
                } else {
                    self.pattern_groups.iter().find(|g| g.id == id).cloned()
                };
                let count = r.count(128)?;
                for _ in 0..count {
                    let slot = usize::try_from(r.i16()?)
                        .map_err(|_| Error::new("negative pattern slot"))?;
                    let stack = decode_slot_767(&mut r)?;
                    if let Some(group) = group.as_mut() {
                        let target = group
                            .slots
                            .get_mut(slot)
                            .ok_or_else(|| Error::new("pattern slot out of bounds"))?;
                        *target = stack;
                    }
                }
                end(&r)?;
                if let Some(group) = group {
                    if let Some(old) = self.pattern_groups.iter_mut().find(|g| g.id == id) {
                        *old = group;
                    } else {
                        self.pattern_groups.push(group);
                    }
                    self.pattern_groups.sort_by(|a, b| {
                        a.name
                            .cmp(&b.name)
                            .then(a.sort_by.cmp(&b.sort_by))
                            .then(a.id.cmp(&b.id))
                    });
                }
                Ok(true)
            }
            CRAFT_CONFIRM_PLAN_CHANNEL => {
                let mut r = Reader::new(bytes);
                let plan_bytes = r.varlong()?;
                let limited = r.bool()?;
                let count = r.count(16384)?;
                let mut plan = Vec::with_capacity(count);
                for _ in 0..count {
                    let kind = r.varint()?;
                    plan.push(PlanEntry {
                        key: decode_key(kind, &mut r)?,
                        missing: r.varlong()?,
                        stored: r.varlong()?,
                        craft: r.varlong()?,
                    });
                }
                end(&r)?;
                self.plan_bytes = plan_bytes;
                self.details.plan_received = true;
                self.details.plan = plan;
                self.details.limited = limited;
                self.details.offset = 0;
                Ok(true)
            }
            CRAFTING_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                if r.i32()? != window {
                    return Ok(false);
                }
                let full = r.bool()?;
                let elapsed = r.varlong()?;
                let remaining = r.varlong()?;
                let total = r.varlong()?;
                let count = r.count(16384)?;
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let serial = r.varlong()?;
                    let active = r.varlong()?;
                    let stored = r.varlong()?;
                    let pending = r.varlong()?;
                    let key = if r.bool()? {
                        let kind = r.varint()?;
                        Some(decode_key(kind, &mut r)?)
                    } else {
                        None
                    };
                    entries.push((
                        serial,
                        CraftingEntry {
                            key,
                            active,
                            stored,
                            pending,
                        },
                    ));
                }
                let suspended = r.bool()?;
                end(&r)?;
                if full {
                    self.details.crafting.clear();
                    self.details.crafting_order.clear();
                }
                for (serial, mut entry) in entries {
                    if entry.active == 0 && entry.stored == 0 && entry.pending == 0 {
                        self.details.crafting.remove(&serial);
                        self.details.crafting_order.retain(|known| *known != serial);
                        continue;
                    }
                    match self.details.crafting.get(&serial) {
                        Some(old) => entry.key = old.key.clone(),
                        // An update for a row the client never saw carries no key: Java drops it.
                        None if entry.key.is_none() => continue,
                        None => self.details.crafting_order.push(serial),
                    }
                    self.details.crafting.insert(serial, entry);
                }
                // CraftingStatusEntry.COMPARATOR, reversed: active + pending, then stored. The sort
                // is stable, so ties keep the order of the LinkedHashMap it sorts.
                let crafting = &self.details.crafting;
                self.details.crafting_order.sort_by(|a, b| {
                    let rank = |serial: &i64| {
                        let entry = &crafting[serial];
                        (entry.active + entry.pending, entry.stored)
                    };
                    rank(b).cmp(&rank(a))
                });
                self.status_entries = self.details.crafting.len();
                self.details.elapsed = elapsed;
                self.details.remaining = remaining;
                self.details.total = total;
                self.details.suspended = suspended;
                Ok(true)
            }
            CRAFTING_JOB_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let id = r.uuid()?;
                let status = r.varint()?;
                let kind = r.varint()?;
                let key = decode_key(kind, &mut r)?;
                let requested = r.i64()?;
                let remaining = r.i64()?;
                end(&r)?;
                self.details
                    .jobs
                    .insert(id, (status, key, requested, remaining));
                Ok(true)
            }
            NETWORK_STATUS_CHANNEL => {
                let mut r = Reader::new(bytes);
                let power_in = r.f64()?;
                let power_usage = r.f64()?;
                let stored_power = r.f64()?;
                let max_power = r.f64()?;
                let channel_power = r.f64()?;
                let channels = r.varint()?;
                let groups = r.count(16384)?;
                let mut network_groups = Vec::with_capacity(groups);
                for _ in 0..groups {
                    let display = Some(decode_key(0, &mut r)?);
                    let missing_channel = r.bool()?;
                    let idle_power = r.f64()?;
                    let generation = r.f64()?;
                    let count = r.varint()?;
                    network_groups.push(NetworkGroupSummary {
                        display,
                        missing_channel,
                        idle_power,
                        generation,
                        count,
                    });
                }
                end(&r)?;
                self.network_groups = network_groups;
                self.stored_power = stored_power;
                self.max_power = max_power;
                self.details.power_in = power_in;
                self.details.power_usage = power_usage;
                self.details.channel_power = channel_power;
                self.details.channels = channels;
                Ok(true)
            }
            AE2_LINK_STATUS => {
                let mut r = Reader::new(bytes);
                let connected = r.bool()?;
                if r.bool()? {
                    let _ = r.nbt()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing link status bytes"));
                }
                self.link_connected = connected;
                Ok(true)
            }
            AE2_CONFIG_VALUE => {
                let mut r = Reader::new(bytes);
                let name = r.string(32767)?;
                let val = r.string(32767)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing config value bytes"));
                }
                self.details.settings.insert(name, val);
                Ok(true)
            }
            "ae2:" => {
                let mut r = Reader::new(bytes);
                if r.varint()? != window {
                    return Ok(false);
                }
                let len = r.count(bytes.len())?;
                let mut fields = Reader::new(r.bytes(len)?);
                if r.remaining() != 0 {
                    return Err(Error::new("trailing ae2 gui sync bytes"));
                }
                if self.variant == Variant::SetStockAmount {
                    let mut initial = None;
                    let mut max = None;
                    loop {
                        match fields.i16()? {
                            -1 => break,
                            1 => initial = Some(fields.i32()?),
                            2 => max = Some(fields.i32()?),
                            id => return Err(Error::new(format!("unknown AE2 stock field {id}"))),
                        }
                    }
                    ae2::gui_sync_end(&mut fields)?;
                    if max.is_some() {
                        self.details.max_stock = max;
                    }
                    if let Some(amount) = initial.filter(|&amount| amount >= 0)
                        && !self.focused
                    {
                        self.amount_input = amount.to_string();
                    }
                } else if matches!(
                    self.variant,
                    Variant::CraftConfirm
                        | Variant::CraftingCpu
                        | Variant::CraftingStatus
                        | Variant::PatternAccessTerm
                ) {
                    // Decode first, commit only after the complete field stream validates.
                    let mut updates = Vec::new();
                    loop {
                        let id = fields.i16()?;
                        if id == -1 {
                            break;
                        }
                        let value = match (self.variant, id) {
                            (Variant::CraftConfirm, 1) => Field::Long(fields.i64()?),
                            (Variant::CraftConfirm, 2) => Field::Int(fields.i32()?),
                            (Variant::CraftConfirm, 3 | 6) => Field::Bool(fields.bool()?),
                            (Variant::CraftConfirm, 7) => {
                                Field::Text(optional_component(&mut fields)?)
                            }
                            (Variant::CraftConfirm, 8) => {
                                Field::Text(read_submit_error(&mut fields, &mut decode_key)?)
                            }
                            (Variant::CraftingCpu | Variant::CraftingStatus, 0)
                            | (Variant::PatternAccessTerm, 1) => Field::Enum(fields.i16()?),
                            (Variant::CraftingCpu | Variant::CraftingStatus, 1) => {
                                Field::Bool(fields.bool()?)
                            }
                            (Variant::CraftingStatus, 8) => {
                                let count = usize::try_from(fields.i32()?)
                                    .ok()
                                    .filter(|n| *n <= 4096)
                                    .ok_or_else(|| Error::new("invalid CPU list size"))?;
                                let mut cpus = Vec::with_capacity(count);
                                for _ in 0..count {
                                    cpus.push(CpuEntry {
                                        serial: fields.i32()?,
                                        storage: fields.i64()?,
                                        coprocessors: fields.i32()?,
                                        name: optional_component(&mut fields)?,
                                        mode: fields.varint()?,
                                        job: generic_stack(&mut fields, &mut decode_key)?,
                                        progress: fields.f32()?,
                                        elapsed: fields.varlong()?,
                                    });
                                }
                                Field::Cpus(cpus)
                            }
                            (Variant::CraftingStatus, 9) => Field::Int(fields.i32()?),
                            _ => return Err(Error::new(format!("unknown AE2 detail field {id}"))),
                        };
                        updates.push((id, value));
                    }
                    ae2::gui_sync_end(&mut fields)?;
                    for (id, value) in updates {
                        match (self.variant, id, value) {
                            (Variant::CraftConfirm, 1, Field::Long(v)) => {
                                self.details.cpu_bytes = v
                            }
                            (Variant::CraftConfirm, 2, Field::Int(v)) => {
                                self.details.coprocessors = v
                            }
                            (Variant::CraftConfirm, 6, Field::Bool(v)) => self.details.no_cpu = v,
                            (Variant::CraftConfirm, 7, Field::Text(v)) => self.details.cpu_name = v,
                            (Variant::CraftConfirm, 8, Field::Text(v)) => {
                                self.details.submit_error = v
                            }
                            (_, 0, Field::Enum(v)) => {
                                self.details.scheduling = v;
                                if self.variant == Variant::CraftingCpu {
                                    self.details.machine_fields.insert(0, v);
                                }
                            }
                            (Variant::PatternAccessTerm, 1, Field::Enum(v)) => {
                                self.details.settings.insert(
                                    "show_pattern_providers".into(),
                                    ["VISIBLE", "NOT_FULL", "ALL"]
                                        .get(v as usize)
                                        .unwrap_or(&"VISIBLE")
                                        .to_string(),
                                );
                            }
                            (_, 1, Field::Bool(v)) => self.details.cant_store = v,
                            (_, 8, Field::Cpus(v)) => self.details.cpus = v,
                            (_, 9, Field::Int(v)) => self.details.selected_cpu = v,
                            _ => {}
                        }
                    }
                } else if !machine_settings(self.variant).is_empty() {
                    let mut settings = self.details.machine_fields.clone();
                    let mut key_types = self.details.key_types.clone();
                    let mut connected_to = self.details.connected_to.clone();
                    let mut unlock_stack = self.details.unlock_stack.clone();
                    loop {
                        let id = fields.i16()?;
                        if id == -1 {
                            break;
                        }
                        match (self.variant, id) {
                            (Variant::PatternProvider, 7) => {
                                unlock_stack = generic_stack(&mut fields, &mut decode_key)?
                            }
                            (Variant::StorageBus, 8) => {
                                connected_to = optional_component(&mut fields)?
                            }
                            (Variant::ImportBus | Variant::ExportBus, 20) => {
                                let count = fields.count(128)?;
                                key_types.clear();
                                for _ in 0..count {
                                    key_types.insert(fields.varint()?, fields.bool()?);
                                }
                            }
                            (_, 0 | 1 | 5 | 6) if self.variant != Variant::PatternProvider => {
                                settings.insert(id, fields.i16()?);
                            }
                            (Variant::CellWorkbench, 2)
                            | (Variant::StorageBus, 3 | 4 | 7)
                            | (Variant::FormationPlane, 7)
                            | (Variant::PatternProvider, 3..=6) => {
                                settings.insert(id, fields.i16()?);
                            }
                            _ => return Err(Error::new(format!("unknown AE2 machine field {id}"))),
                        }
                    }
                    ae2::gui_sync_end(&mut fields)?;
                    self.details.machine_fields = settings;
                    self.details.key_types = key_types;
                    self.details.connected_to = connected_to;
                    self.details.unlock_stack = unlock_stack;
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
                    self.craft_amount_action()
                } else if self.variant == Variant::SetStockAmount {
                    self.stock_amount_action(container_id)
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
        let digits = if matches!(
            self.variant,
            Variant::StorageLevelEmitter | Variant::EnergyLevelEmitter
        ) {
            19
        } else {
            10
        };
        let accepts_equals = matches!(self.variant, Variant::CraftAmount | Variant::SetStockAmount);
        for ch in text.chars() {
            if ch == '=' && accepts_equals && self.amount_input.is_empty() {
                self.amount_input.push(ch);
            } else if ch.is_ascii_digit()
                && self.amount_input.trim_start_matches('=').len() < digits
            {
                self.amount_input.push(ch);
            }
        }
    }

    pub(super) fn wheel(&mut self, point: (f32, f32), delta: f32) -> bool {
        if !contains(
            [0.0, 0.0, self.variant.size().0, self.variant.size().1],
            point,
        ) {
            return false;
        }
        if self.variant == Variant::PatternAccessTerm {
            let max = self
                .pattern_groups
                .get(self.details.pattern_group)
                .map_or(0, |g| g.slots.len().div_ceil(9).saturating_sub(5));
            self.details.pattern_offset = self
                .details
                .pattern_offset
                .saturating_add_signed(-delta.signum() as isize)
                .min(max);
        } else {
            self.details.offset = self
                .details
                .offset
                .saturating_add_signed(-delta.signum() as isize)
                .min(self.detail_rows().len().saturating_sub(5));
        }
        true
    }

    pub(super) fn visible_items(&self) -> Vec<((f32, f32), &Stack)> {
        if self.variant == Variant::PatternAccessTerm {
            return self
                .pattern_groups
                .get(self.details.pattern_group)
                .map(|g| {
                    g.slots
                        .iter()
                        .skip(self.details.pattern_offset * 9)
                        .take(45)
                        .enumerate()
                        .filter_map(|(i, s)| {
                            s.as_ref().map(|s| {
                                (
                                    (8.0 + (i % 9) as f32 * 18.0, 36.0 + (i / 9) as f32 * 18.0),
                                    s,
                                )
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
        }
        let keys: Vec<Option<&Key>> = match self.variant {
            Variant::CraftConfirm => self.details.plan.iter().map(|e| Some(&e.key)).collect(),
            Variant::CraftingStatus if self.details.show_cpu_items => {
                self.crafting_rows().map(|e| e.key.as_ref()).collect()
            }
            Variant::CraftingStatus => self
                .details
                .cpus
                .iter()
                .map(|e| e.job.as_ref().map(|(key, _)| key))
                .collect(),
            Variant::CraftingCpu => self.crafting_rows().map(|e| e.key.as_ref()).collect(),
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => self
                .network_groups
                .iter()
                .map(|e| e.display.as_ref())
                .collect(),
            _ => Vec::new(),
        };
        keys.into_iter()
            .skip(self.details.offset)
            .take(5)
            .enumerate()
            .filter_map(|(i, k)| {
                k.and_then(|k| k.item.as_ref())
                    .map(|s| ((8.0, 64.0 + i as f32 * 20.0), s))
            })
            .collect()
    }

    fn detail_rows(&self) -> Vec<String> {
        match self.variant {
            Variant::CraftConfirm => self
                .details
                .plan
                .iter()
                .map(|e| {
                    format!(
                        "S:{} C:{} M:{} {}",
                        e.stored, e.craft, e.missing, e.key.name
                    )
                })
                .collect(),
            Variant::CraftingStatus if self.details.show_cpu_items => self
                .crafting_rows()
                .map(|e| {
                    format!(
                        "S:{} A:{} P:{} {}",
                        e.stored,
                        e.active,
                        e.pending,
                        e.key.as_ref().map_or("?", |k| k.name.as_str())
                    )
                })
                .collect(),
            Variant::CraftingStatus => self
                .details
                .cpus
                .iter()
                .map(|c| {
                    format!(
                        "{} {}B {}x {} {:.0}% {}ns mode{}",
                        c.name
                            .clone()
                            .unwrap_or_else(|| format!("CPU {}", c.serial)),
                        c.storage,
                        c.coprocessors,
                        c.job.as_ref().map_or("Idle", |(k, _)| k.name.as_str()),
                        c.progress * 100.0,
                        c.elapsed,
                        c.mode
                    )
                })
                .collect(),
            Variant::CraftingCpu => self
                .crafting_rows()
                .map(|e| {
                    format!(
                        "S:{} A:{} P:{} {}",
                        e.stored,
                        e.active,
                        e.pending,
                        e.key.as_ref().map_or("?", |k| k.name.as_str())
                    )
                })
                .collect(),
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => self
                .network_groups
                .iter()
                .map(|g| {
                    format!(
                        "{} x{} {} {:.2}/{:.2}AE",
                        g.display.as_ref().map_or("?", |k| k.name.as_str()),
                        g.count,
                        if g.missing_channel { "No channel" } else { "" },
                        g.idle_power,
                        g.generation
                    )
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut nodes: Vec<Node> = self
            .action_buttons()
            .iter()
            .enumerate()
            .map(|(idx, (action, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{action}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: match *action {
                        "startJob" => {
                            self.details.plan_received
                                && !self.details.limited
                                && !self.details.no_cpu
                        }
                        "cancelCrafting" | "toggleScheduling" => !self.details.crafting.is_empty(),
                        "confirm" if self.variant == Variant::CraftAmount => {
                            self.entered_amount(1, i64::from(i32::MAX)).is_some()
                        }
                        _ => true,
                    },
                }
            })
            .collect();
        for (i, label) in self
            .detail_rows()
            .into_iter()
            .skip(self.details.offset)
            .take(5)
            .enumerate()
        {
            nodes.push(Node {
                id: format!("{}-detail-{}", self.variant.id(), self.details.offset + i),
                kind: Kind::Row,
                label: Some(label),
                rect: [ox + 8.0, oy + 64.0 + i as f32 * 20.0, 126.0, 19.0],
                enabled: true,
            });
        }
        if self.variant == Variant::PatternAccessTerm
            && let Some(group) = self.pattern_groups.get(self.details.pattern_group)
        {
            nodes.push(Node {
                id: format!("ae2-pattern-group-{}", group.id),
                kind: Kind::Button,
                label: Some(group.name.clone()),
                rect: [ox + 8.0, oy + 18.0, 162.0, 15.0],
                enabled: true,
            });
            for i in 0..45 {
                let slot = self.details.pattern_offset * 9 + i;
                if slot >= group.slots.len() {
                    break;
                }
                nodes.push(Node {
                    id: format!("ae2-pattern-{}-{slot}", group.id),
                    kind: Kind::Button,
                    label: Some(format!("{} slot {}", group.name, slot + 1)),
                    rect: [
                        ox + 8.0 + (i % 9) as f32 * 18.0,
                        oy + 36.0 + (i / 9) as f32 * 18.0,
                        18.0,
                        18.0,
                    ],
                    enabled: self.link_connected,
                });
            }
        }
        if self.has_amount_field() {
            let [x, y, w, h] = self.amount_rect();
            nodes.push(Node {
                id: format!("{}-amount", self.variant.id()),
                kind: Kind::Field,
                label: Some("Amount".into()),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        for (id, label, [x, y, w, h]) in self.configuration_controls() {
            nodes.push(Node {
                id: format!("{}-config-{id}", self.variant.id()),
                kind: Kind::Button,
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
        if let Some(terminal) = &self.terminal {
            terminal.draw_embedded(batch, atlas, (ox, oy), heading);
        } else {
            batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        }
        if self.variant == Variant::PatternAccessTerm
            && let Some(group) = self.pattern_groups.get(self.details.pattern_group)
        {
            batch.text(atlas, &group.name, ox + 8.0, oy + 21.0, 0xff202020, false);
            for i in 0..45.min(
                group
                    .slots
                    .len()
                    .saturating_sub(self.details.pattern_offset * 9),
            ) {
                recessed_panel(
                    batch,
                    atlas,
                    [
                        ox + 8.0 + (i % 9) as f32 * 18.0,
                        oy + 36.0 + (i / 9) as f32 * 18.0,
                        18.0,
                        18.0,
                    ],
                    0xff999999,
                );
            }
            if let Some(line) = group.tooltip.first() {
                batch.text(atlas, line, ox + 8.0, oy + 128.0, 0xff404040, false);
            }
        }
        let summary = match self.variant {
            Variant::CraftConfirm => format!(
                "{}B {} {}",
                self.plan_bytes,
                if self.details.limited { "Partial" } else { "" },
                self.details
                    .cpu_name
                    .as_deref()
                    .unwrap_or(if self.details.no_cpu {
                        "No CPU"
                    } else {
                        "Automatic CPU"
                    })
            ),
            Variant::CraftingCpu | Variant::CraftingStatus => format!(
                "{}/{} {} {}",
                self.details.remaining,
                self.details.total,
                if self.details.suspended {
                    "Suspended"
                } else {
                    "Running"
                },
                if self.details.cant_store {
                    "Storage full"
                } else {
                    ""
                }
            ),
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => format!(
                "{:.1}/{:.1}AE {}ch",
                self.stored_power, self.max_power, self.details.channels
            ),
            _ => String::new(),
        };
        if !summary.is_empty() {
            batch.text(atlas, &summary, ox + 8.0, oy + 44.0, 0xff202020, false);
        }
        let secondary = match self.variant {
            Variant::CraftConfirm => format!(
                "CPU {}B / {} coprocessors",
                self.details.cpu_bytes, self.details.coprocessors
            ),
            Variant::CraftingCpu | Variant::CraftingStatus => format!(
                "Elapsed {}ns mode {}",
                self.details.elapsed, self.details.scheduling
            ),
            Variant::NetworkStatus | Variant::ControllerNetworkStatus => format!(
                "In {:.2} Out {:.2} Channels {:.2}AE",
                self.details.power_in, self.details.power_usage, self.details.channel_power
            ),
            _ => String::new(),
        };
        if !secondary.is_empty() {
            let start = batch.vertices.len();
            batch.text(atlas, &secondary, ox + 8.0, oy + 54.0, 0xff404040, false);
            batch.clip_since(start, ox + 8.0, oy + 54.0, ox + 134.0, oy + 63.0);
        }
        if let Some(error) = &self.details.submit_error {
            batch.text(atlas, error, ox + 8.0, oy + 178.0, 0xffaa2020, false);
        }
        for (i, label) in self
            .detail_rows()
            .iter()
            .skip(self.details.offset)
            .take(5)
            .enumerate()
        {
            let top = oy + 64.0 + i as f32 * 20.0;
            let start = batch.vertices.len();
            batch.text(atlas, label, ox + 27.0, top + 4.0, 0xff202020, false);
            batch.clip_since(start, ox + 27.0, top, ox + 134.0, top + 19.0);
        }
        if self.has_amount_field() {
            let [x, y, w, h] = self.amount_rect();
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xff242424);
            let start = batch.vertices.len();
            let shift = (HudBatch::text_width(atlas, &self.amount_input) - w + 8.0).max(0.0);
            batch.text(
                atlas,
                &self.amount_input,
                ox + x + 4.0 - shift,
                oy + y + 4.0,
                u32::MAX,
                false,
            );
            batch.clip_since(start, ox + x + 2.0, oy + y, ox + x + w - 2.0, oy + y + h);
        }
        let point = (cursor.0 - ox, cursor.1 - oy);
        for (_, label, [x, y, w, h]) in self.configuration_controls() {
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffaaaaaa);
            let start = batch.vertices.len();
            batch.text(atlas, &label, ox + x + 3.0, oy + y + 4.0, 0xff202020, false);
            batch.clip_since(start, ox + x, oy + y, ox + x + w, oy + y + h);
        }
        for (idx, (action, label)) in self.action_buttons().iter().enumerate() {
            let rect @ [x, y, bw, bh] = self.button_rect(idx);
            let fill = if self.variant == Variant::CraftAmount
                && *action == "confirm"
                && self.entered_amount(1, i64::from(i32::MAX)).is_none()
            {
                0xff888888
            } else if contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            let label = if self.variant == Variant::CraftAmount && *action == "returnToParent" {
                "<"
            } else {
                *label
            };
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
        if contains([8.0, 64.0, 126.0, 100.0], point) {
            let index = self.details.offset + ((point.1 - 64.0) / 20.0) as usize;
            if let Some(label) = self.detail_rows().get(index) {
                let width = HudBatch::text_width(atlas, label).min(batch.width - 16.0);
                let x = (cursor.0 + 8.0).min(batch.width - width - 8.0).max(0.0);
                let y = (cursor.1 + 12.0).min(batch.height - 18.0).max(0.0);
                batch.fill(atlas, x, y, width + 8.0, 14.0, 0xff181020);
                let start = batch.vertices.len();
                batch.text(atlas, label, x + 4.0, y + 3.0, 0xffffffff, false);
                batch.clip_since(start, x, y, x + width + 8.0, y + 14.0);
            }
        }
    }
}

enum Field {
    Int(i32),
    Long(i64),
    Bool(bool),
    Text(Option<String>),
    Enum(i16),
    Cpus(Vec<CpuEntry>),
}
fn machine_settings(variant: Variant) -> &'static [(i16, &'static str)] {
    match variant {
        Variant::CellWorkbench => &[(1, "fuzzy_mode"), (2, "copy_mode")],
        Variant::ImportBus => &[(0, "redstone_controlled"), (1, "fuzzy_mode")],
        Variant::ExportBus => &[
            (0, "redstone_controlled"),
            (1, "fuzzy_mode"),
            (5, "craft_only"),
            (6, "scheduling_mode"),
        ],
        Variant::StorageBus => &[
            (4, "storage_filter"),
            (7, "filter_on_extract"),
            (1, "fuzzy_mode"),
            (3, "access"),
        ],
        Variant::Interface => &[(1, "fuzzy_mode")],
        Variant::PatternProvider => &[
            (3, "blocking_mode"),
            (5, "lock_crafting_mode"),
            (4, "pattern_access_terminal"),
        ],
        Variant::FormationPlane => &[(7, "place_block"), (1, "fuzzy_mode")],
        Variant::StorageLevelEmitter => &[
            (0, "redstone_emitter"),
            (5, "craft_via_redstone"),
            (1, "fuzzy_mode"),
        ],
        Variant::EnergyLevelEmitter => &[(0, "redstone_emitter")],
        Variant::CraftingCpu => &[(0, "crafting_scheduling_mode")],
        _ => &[],
    }
}
fn machine_setting_label(setting: &str, ordinal: i16) -> String {
    let values: &[&str] = match setting {
        "fuzzy_mode" => &["Ignore all", "99%", "75%", "50%", "25%"],
        "redstone_controlled" | "redstone_emitter" => {
            &["Ignore", "Low signal", "High signal", "Pulse"]
        }
        "copy_mode" => &["Clear on remove", "Keep on remove"],
        "crafting_scheduling_mode" => &["Any", "Players only", "Machines only"],
        "access" => &["No access", "Read", "Write", "Read/write"],
        "storage_filter" => &["All", "Extractable"],
        "scheduling_mode" => &["Default", "Round robin", "Random"],
        "lock_crafting_mode" => &[
            "Unlocked",
            "Until pulse",
            "While high",
            "While low",
            "Until result",
        ],
        _ => &["Yes", "No", "Undecided"],
    };
    usize::try_from(ordinal)
        .ok()
        .and_then(|i| values.get(i))
        .unwrap_or(&"Unknown")
        .to_string()
}
fn end(r: &Reader<'_>) -> Result<()> {
    if r.remaining() != 0 {
        Err(Error::new("trailing AE2 detail bytes"))
    } else {
        Ok(())
    }
}
fn read_component(r: &mut Reader<'_>) -> Result<String> {
    Ok(comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain())
}
fn optional_component(r: &mut Reader<'_>) -> Result<Option<String>> {
    if r.bool()? {
        Ok(Some(read_component(r)?))
    } else {
        Ok(None)
    }
}
fn generic_stack(
    r: &mut Reader<'_>,
    decode: &mut impl FnMut(i32, &mut Reader<'_>) -> Result<Key>,
) -> Result<Option<(Key, i64)>> {
    if !r.bool()? {
        return Ok(None);
    }
    let kind = r.varint()?;
    Ok(Some((decode(kind, r)?, r.varlong()?)))
}
fn read_submit_error(
    r: &mut Reader<'_>,
    decode: &mut impl FnMut(i32, &mut Reader<'_>) -> Result<Key>,
) -> Result<Option<String>> {
    if !r.bool()? {
        return Ok(None);
    }
    if r.bool()? {
        return Ok(None);
    }
    let code = r.varint()?;
    let message = match code {
        0 => "Incomplete plan".into(),
        1 => "No CPU".into(),
        2 => format!(
            "CPUs offline:{} busy:{} too small:{} excluded:{}",
            r.i32()?,
            r.i32()?,
            r.i32()?,
            r.i32()?
        ),
        3 => "CPU busy".into(),
        4 => "CPU offline".into(),
        5 => "CPU too small".into(),
        6 => generic_stack(r, decode)?.map_or("Missing ingredient".into(), |(key, count)| {
            format!("Missing {} x{}", key.name, count)
        }),
        _ => return Err(Error::new("unknown crafting submit error")),
    };
    Ok(Some(message))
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
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Variant::from_id(id).map(tests::open_extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;
    use horizon_world::nbt::Tag;

    #[test]
    fn pattern_modes_retain_sync_fields_and_hide_inactive_slots() {
        let mut state = State::open(
            Variant::PatternTerm,
            &open_extra(Variant::PatternTerm),
            None,
        )
        .unwrap();
        let mut fields = Writer::new();
        fields.i16(94);
        fields.bool(true);
        fields.string("minecraft:stone_slab");
        fields.i16(95);
        fields.bool(true);
        fields.i16(96);
        fields.bool(true);
        fields.i16(97);
        fields.i16(3);
        fields.i16(-1);
        let mut w = Writer::new();
        w.varint(8);
        w.byte_array(&fields.data);
        assert!(
            state
                .payload(8, "ae2:", &w.data, |_, _| unreachable!())
                .unwrap()
        );
        let terminal = state.terminal.as_ref().unwrap();
        assert_eq!(terminal.encoding_mode, 3);
        assert!(terminal.substitute && terminal.substitute_fluids);
        assert_eq!(
            terminal.stonecutting_recipe.as_deref(),
            Some("minecraft:stone_slab")
        );
        let start = 300 + state.before_player();
        assert_eq!(state.slot_position(start), Some((-10000.0, -10000.0)));
        assert_eq!(state.slot_position(start + 118), Some((8.0, 84.0)));
        let [x, y, _, _] = state.configuration_controls()[0].2;
        let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), 0, 8) else {
            panic!("missing mode action")
        };
        assert_eq!(channel, "ae2:gui_action");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.string(128).unwrap(), "setMode");
        assert!(r.bool().unwrap());
        assert_eq!(r.string(128).unwrap(), "\"CRAFTING\"");
    }

    fn block_locator() -> Vec<u8> {
        let mut w = Writer::new();
        w.string("appeng.menu.locator.BlockEntityLocator");
        w.i64(pack_block_pos([1, 64, -2]));
        w.bool(false);
        w.data
    }

    pub(super) fn open_extra(v: Variant) -> Vec<u8> {
        match v {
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
                w.varint(0); // Item key type.
                w.varint(1); // Item stack count.
                w.varint(4); // Registry ID.
                w.varint(0);
                w.varint(0);
                w.varlong(64); // Stored amount.
                w.varlong(128); // Reporting value.
                w.data
            }
            Variant::WirelessCraftingTerm => {
                let mut w = Writer::new();
                w.string("appeng.menu.locator.InventoryItemLocator");
                w.i32(3);
                w.bool(false);
                w.bool(false);
                w.data
            }
            _ => block_locator(),
        }
    }

    #[test]
    fn opens_all_twenty_ae2_extra_variants_and_maps_slots() {
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            assert_eq!(v.id(), id);
            let mut st = State::open(v, &open_extra(v), Some(2)).unwrap();
            let own = st.before_player();
            if v.has_player_inv() {
                assert_eq!(st.incoming_slot(own), Some(0));
                assert_eq!(st.outgoing_slot(35), Some(own + 35));
            }
            if v.has_toolbox() {
                let with_tb = st.wire_slot_count();
                let own_with_toolbox = st.slot_count();
                assert_eq!(st.sync_contents_count(with_tb), Some(own_with_toolbox));
                assert_eq!(
                    st.sync_contents_count(with_tb - TOOLBOX_SLOTS),
                    Some(own_with_toolbox - TOOLBOX_SLOTS)
                );
                assert!(!st.toolbox);
                assert_eq!(st.sync_contents_count(with_tb), Some(own_with_toolbox));
                assert!(st.toolbox);
            }
            assert!(st.slot_count() <= 200);
            let _ = st.nodes((10.0, 20.0));
        }
    }

    #[test]
    fn crafting_terminals_search_and_act_on_the_shared_me_inventory() {
        for variant in [
            Variant::CraftingTerm,
            Variant::WirelessCraftingTerm,
            Variant::PatternTerm,
        ] {
            let mut state = State::open(variant, &open_extra(variant), None).unwrap();
            let first_player = state.before_player();
            assert_eq!(state.incoming_slot(first_player), Some(0));
            assert_eq!(state.outgoing_slot(35), Some(first_player + 35));

            let mut data = Writer::new();
            data.varint(12);
            data.bool(true);
            data.varint(1);
            data.varlong(302);
            data.bool(true);
            data.varint(0);
            for field in [1, 4, 0, 0] {
                data.varint(field);
            }
            data.varlong(0);
            data.varlong(0);
            data.bool(true);
            let decode_key = |kind, reader: &mut Reader<'_>| {
                assert_eq!(kind, 0);
                Ok(Key {
                    name: "Cobblestone".into(),
                    resource: "minecraft:cobblestone".into(),
                    item: decode_slot_767(reader)?,
                })
            };
            assert!(
                !state
                    .payload(11, "ae2:me_inventory_update", &data.data, decode_key)
                    .unwrap()
            );
            assert!(
                state
                    .payload(12, "ae2:set_link_status", &[1, 0], |_, _| unreachable!())
                    .unwrap()
            );
            assert!(
                state
                    .payload(12, "ae2:me_inventory_update", &data.data, decode_key)
                    .unwrap()
            );
            let terminal = state.terminal.as_mut().unwrap();
            assert_eq!(terminal.visible_entries().count(), 1);

            let [x, y, _, _] = ae2::SEARCH;
            assert!(matches!(
                terminal.click((x + 1.0, y + 1.0), 0, false, false, false, false, 12),
                Click::Consumed
            ));
            assert!(terminal.search_focused());
            terminal.push_search("dirt");
            assert_eq!(terminal.visible_entries().count(), 0);
            terminal.clear_search();
            terminal.push_search("cobble");
            let (entry, _) = terminal.visible_entries().next().unwrap();
            let Click::Send("ae2:me_interaction", packet) =
                terminal.click(entry, 0, false, false, false, false, 12)
            else {
                panic!("expected autocraft from an unstocked craftable entry");
            };
            let mut reader = Reader::new(&packet);
            assert_eq!(reader.i32().unwrap(), 12);
            assert_eq!(reader.varlong().unwrap(), 302);
            assert_eq!(reader.varint().unwrap(), 18);
            assert_eq!(reader.remaining(), 0);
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
            st.payload(4, PATTERN_ACCESS_CHANNEL, &pa.data, |_, _| unreachable!())
                .unwrap()
        );
        assert_eq!(st.pattern_groups.len(), 1);
        assert!(
            st.payload(4, CLEAR_PATTERN_ACCESS_CHANNEL, &[], |_, _| unreachable!())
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
        cs.bool(true);
        cs.varint(0);
        item(&mut cs, 7);
        cs.bool(true); // suspended
        assert!(
            st.payload(4, CRAFTING_STATUS_CHANNEL, &cs.data, item_key)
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
        ns.varint(1);
        ns.varint(4);
        ns.varint(0);
        ns.varint(0);
        ns.bool(false);
        ns.f64(0.5);
        ns.f64(0.0);
        ns.varint(4);
        assert!(
            st.payload(4, NETWORK_STATUS_CHANNEL, &ns.data, |kind, reader| {
                assert_eq!(kind, 0);
                Ok(Key {
                    name: "k".into(),
                    resource: "minecraft:stone".into(),
                    item: decode_slot_767(reader)?,
                })
            })
            .unwrap()
        );
        assert_eq!(st.network_groups.len(), 1);

        // GuiDataSyncPacket ("ae2:")
        let mut gs = Writer::new();
        gs.varint(4);
        gs.byte_array(&[0xff, 0xff]);
        assert!(
            st.payload(4, "ae2:", &gs.data, |_, _| unreachable!())
                .unwrap()
        );

        // Truncated/trailing rejection
        assert!(
            st.payload(
                4,
                CRAFTING_STATUS_CHANNEL,
                &cs.data[..cs.data.len() - 1],
                item_key
            )
            .is_err()
        );
        assert!(
            st.payload(4, CLEAR_PATTERN_ACCESS_CHANNEL, &[1], |_, _| unreachable!())
                .is_err()
        );
    }
    fn item_key(kind: i32, r: &mut Reader<'_>) -> Result<Key> {
        assert_eq!(kind, 0);
        let item = decode_slot_767(r)?;
        Ok(Key {
            name: format!("Item {}", item.as_ref().map_or(0, |s| s.item)),
            resource: "minecraft:test".into(),
            item,
        })
    }
    fn item(w: &mut Writer, id: i32) {
        for v in [1, id, 0, 0] {
            w.varint(v);
        }
    }

    #[test]
    fn pattern_access_keeps_nonzero_slots_and_addresses_selected_provider() {
        let mut state = State::open(
            Variant::PatternAccessTerm,
            &open_extra(Variant::PatternAccessTerm),
            None,
        )
        .unwrap();
        let mut w = Writer::new();
        w.varlong(-123);
        w.bool(true);
        w.varint(10);
        w.varlong(42);
        w.bool(false);
        w.nbt(&Tag::String("Assembler".into()));
        w.varint(1);
        w.nbt(&Tag::String("Level 2".into()));
        w.varint(1);
        w.i16(8);
        item(&mut w, 4);
        assert!(
            state
                .payload(8, PATTERN_ACCESS_CHANNEL, &w.data, item_key)
                .unwrap()
        );
        assert_eq!(state.pattern_groups[0].slots[8].as_ref().unwrap().item, 4);
        assert_eq!(state.visible_items()[0].0, (152.0, 36.0));
        let Click::Send(channel, bytes) = state.pattern_click((153.0, 37.0), 0, true, false, 8)
        else {
            panic!("missing pattern action")
        };
        assert_eq!(channel, "ae2:inventory_action");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.i32().unwrap(), 8);
        assert_eq!(r.i64().unwrap(), -123);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
        let mut bad = Writer::new();
        bad.varlong(-123);
        bad.bool(false);
        bad.varint(1);
        bad.i16(10);
        bad.varint(0);
        assert!(
            state
                .payload(8, PATTERN_ACCESS_CHANNEL, &bad.data, item_key)
                .is_err()
        );
        assert!(state.pattern_groups[0].slots[8].is_some());
        let mut delta = Writer::new();
        delta.varlong(-123);
        delta.bool(false);
        delta.varint(1);
        delta.i16(8);
        delta.varint(0);
        assert!(
            state
                .payload(8, PATTERN_ACCESS_CHANNEL, &delta.data, item_key)
                .unwrap()
        );
        assert!(state.pattern_groups[0].slots[8].is_none());
        let Click::Send(_, bytes) = state.quick_move_player_pattern(8, 17) else {
            panic!("missing quick move")
        };
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.varint().unwrap(), 17);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varlong().unwrap(), -123);
    }

    #[test]
    fn cpu_lists_select_actual_serial_and_incremental_rows_keep_keys() {
        let mut state = State::open(
            Variant::CraftingStatus,
            &open_extra(Variant::CraftingStatus),
            None,
        )
        .unwrap();
        let mut fields = Writer::new();
        fields.i16(0);
        fields.i16(2);
        fields.i16(1);
        fields.bool(true);
        fields.i16(8);
        fields.i32(2);
        for (serial, busy) in [(37, true), (91, false)] {
            fields.i32(serial);
            fields.i64(4096);
            fields.i32(4);
            fields.bool(true);
            fields.nbt(&Tag::String(if busy { "First" } else { "Second" }.into()));
            fields.varint(0);
            fields.bool(busy);
            if busy {
                fields.varint(0);
                item(&mut fields, 7);
                fields.varlong(64);
            }
            fields.f32(0.5);
            fields.varlong(500);
        }
        fields.i16(9);
        fields.i32(37);
        fields.i16(-1);
        let mut packet = Writer::new();
        packet.varint(8);
        packet.byte_array(&fields.data);
        assert!(!state.payload(9, "ae2:", &packet.data, item_key).unwrap());
        assert!(state.details.cpus.is_empty());
        assert!(state.payload(8, "ae2:", &packet.data, item_key).unwrap());
        assert_eq!(state.details.cpus[1].serial, 91);
        assert!(state.details.cant_store);
        assert_eq!(state.visible_items().len(), 1);
        let Click::Send(channel, bytes) = state.click((20.0, 85.0), 0, 8) else {
            panic!("CPU row must select")
        };
        assert_eq!(channel, "ae2:gui_action");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.string(128).unwrap(), "selectCpu");
        assert!(r.bool().unwrap());
        assert_eq!(r.string(128).unwrap(), "91");
        for (full, has_key, active) in [(true, true, 12), (false, false, 3)] {
            let mut w = Writer::new();
            w.i32(8);
            w.bool(full);
            w.varlong(100);
            w.varlong(8);
            w.varlong(16);
            w.varint(1);
            w.varlong(55);
            w.varlong(active);
            w.varlong(2);
            w.varlong(1);
            w.bool(has_key);
            if has_key {
                w.varint(0);
                item(&mut w, 7);
            }
            w.bool(true);
            assert!(
                state
                    .payload(8, CRAFTING_STATUS_CHANNEL, &w.data, item_key)
                    .unwrap()
            );
        }
        assert_eq!(state.details.crafting[&55].active, 3);
        assert_eq!(
            state.details.crafting[&55]
                .key
                .as_ref()
                .unwrap()
                .item
                .as_ref()
                .unwrap()
                .item,
            7
        );
        assert!(state.details.suspended);
    }

    #[test]
    fn crafting_plan_is_atomic_and_retains_amounts_and_cpu_error_details() {
        let mut state = State::open(
            Variant::CraftConfirm,
            &open_extra(Variant::CraftConfirm),
            None,
        )
        .unwrap();
        let mut plan = Writer::new();
        plan.varlong(400);
        plan.bool(true);
        plan.varint(1);
        plan.varint(0);
        item(&mut plan, 9);
        plan.varlong(3);
        plan.varlong(5);
        plan.varlong(8);
        assert!(
            state
                .payload(8, CRAFT_CONFIRM_PLAN_CHANNEL, &plan.data, item_key)
                .unwrap()
        );
        assert_eq!(state.details.plan[0].missing, 3);
        assert_eq!(state.visible_items().len(), 1);
        plan.u8(1);
        assert!(
            state
                .payload(8, CRAFT_CONFIRM_PLAN_CHANNEL, &plan.data, item_key)
                .is_err()
        );
        assert_eq!(state.plan_bytes, 400);
        let [x, y, _, _] = state.button_rect(0);
        assert!(matches!(
            state.click((x + 1.0, y + 1.0), 0, 8),
            Click::Consumed
        ));
        let mut fields = Writer::new();
        fields.i16(1);
        fields.i64(8192);
        fields.i16(2);
        fields.i32(4);
        fields.i16(6);
        fields.bool(false);
        fields.i16(8);
        fields.bool(true);
        fields.bool(false);
        fields.varint(2);
        for v in [1, 2, 3, 4] {
            fields.i32(v);
        }
        fields.i16(-1);
        let mut packet = Writer::new();
        packet.varint(8);
        packet.byte_array(&fields.data);
        assert!(state.payload(8, "ae2:", &packet.data, item_key).unwrap());
        assert_eq!(state.details.cpu_bytes, 8192);
        assert!(
            state
                .details
                .submit_error
                .as_ref()
                .unwrap()
                .contains("excluded:4")
        );
    }

    /// AE2 `DataSynchronization.writeUpdate` for enum fields: `(short id, short ordinal)` pairs
    /// closed by `writeVarInt(-1)`, wrapped as the byte array of a `GuiDataSyncPacket`.
    fn gui_sync_update(window: i32, enum_fields: &[(i16, i16)]) -> Vec<u8> {
        let mut fields = Writer::new();
        for &(id, ordinal) in enum_fields {
            fields.i16(id);
            fields.i16(ordinal);
        }
        fields.varint(-1);
        let mut packet = Writer::new();
        packet.varint(window);
        packet.byte_array(&fields.data);
        packet.data
    }

    fn read_gui_action(bytes: &[u8]) -> (i32, String, Option<String>) {
        let mut reader = Reader::new(bytes);
        let window = reader.varint().unwrap();
        let action = reader.string(32767).unwrap();
        let json = reader
            .bool()
            .unwrap()
            .then(|| reader.string(32767).unwrap());
        assert_eq!(reader.remaining(), 0);
        (window, action, json)
    }

    /// Server setting buttons in the screen's `addToLeftToolbar` order: setting name, the
    /// `@GuiSync` id `loadSettingsFromHost` loads it into, and the label of enum ordinal 1.
    fn assert_server_settings(variant: Variant, toolbar: &[(&str, i16, &str)], foreign: i16) {
        let id = variant.id();
        let mut state = State::open(variant, &open_extra(variant), None).unwrap();
        let synced: Vec<(i16, i16)> = toolbar.iter().map(|&(_, field, _)| (field, 1)).collect();
        let update = gui_sync_update(7, &synced);
        assert!(
            state
                .payload(7, "ae2:", &update, |_, _| unreachable!())
                .unwrap()
        );
        let controls = state.configuration_controls();
        assert_eq!(controls.len(), toolbar.len(), "{id}");
        for ((name, label, _), &(setting, field, value)) in controls.iter().zip(toolbar) {
            assert_eq!(*name, setting, "{id}");
            assert_eq!(
                state.details.machine_fields.get(&field),
                Some(&1),
                "{id} {setting}"
            );
            assert_eq!(
                *label,
                format!("{}: {value}", setting.replace('_', " ")),
                "{id}"
            );
        }
        for (setting, _, [x, y, _, _]) in controls {
            for (button, backwards) in [(0, false), (1, true)] {
                let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), button, 7) else {
                    panic!("{id} {setting}: expected a ConfigButtonPacket");
                };
                assert_eq!(channel, "ae2:config_button");
                let mut reader = Reader::new(&bytes);
                assert_eq!(reader.string(32767).unwrap(), setting);
                assert_eq!(reader.bool().unwrap(), backwards);
                assert_eq!(reader.remaining(), 0);
            }
        }
        let before = state.details.machine_fields.clone();
        let foreign_update = gui_sync_update(7, &[(toolbar[0].1, 2), (foreign, 0)]);
        let result = state.payload(7, "ae2:", &foreign_update, |_, _| unreachable!());
        assert!(result.is_err(), "{id} accepted field {foreign}");
        assert_eq!(state.details.machine_fields, before, "{id}");
    }

    fn assert_upgrades_then_config(variant: Variant, own_before_player: usize) {
        let state = State::open(variant, &open_extra(variant), None).unwrap();
        assert_eq!(state.before_player(), own_before_player, "{}", variant.id());
        assert_eq!(state.slot_count(), own_before_player, "{}", variant.id());
        assert_eq!(state.wire_slot_count(), own_before_player + 36);
        assert_eq!(state.incoming_slot(own_before_player), Some(0));
    }

    #[test]
    fn gui_sync_accepts_the_varint_terminator_and_rejects_damaged_tails() {
        let mut state =
            State::open(Variant::ImportBus, &open_extra(Variant::ImportBus), None).unwrap();
        let update = gui_sync_update(2, &[(0, 3)]);
        assert_eq!(
            update[update.len() - 5..],
            [0xff_u8, 0xff, 0xff, 0xff, 0x0f]
        );
        assert!(
            state
                .payload(2, "ae2:", &update, |_, _| unreachable!())
                .unwrap()
        );
        assert_eq!(state.details.machine_fields.get(&0), Some(&3));
        let mut damaged = gui_sync_update(2, &[(0, 1)]);
        *damaged.last_mut().unwrap() = 0x0e;
        assert!(
            state
                .payload(2, "ae2:", &damaged, |_, _| unreachable!())
                .is_err()
        );
        let mut longer = gui_sync_update(2, &[(0, 1)]);
        longer[1] += 1;
        longer.push(0);
        assert!(
            state
                .payload(2, "ae2:", &longer, |_, _| unreachable!())
                .is_err()
        );
        assert_eq!(state.details.machine_fields.get(&0), Some(&3));

        let mut pattern = State::open(
            Variant::PatternTerm,
            &open_extra(Variant::PatternTerm),
            None,
        )
        .unwrap();
        let mut fields = Writer::new();
        fields.i16(97);
        fields.i16(1);
        fields.varint(-1);
        let mut packet = Writer::new();
        packet.varint(4);
        packet.byte_array(&fields.data);
        assert!(
            pattern
                .payload(4, "ae2:", &packet.data, |_, _| unreachable!())
                .unwrap()
        );
        assert_eq!(pattern.terminal.as_ref().unwrap().encoding_mode, 1);
    }

    #[test]
    fn import_bus_toolbar_and_expandable_config_follow_io_bus_screen() {
        assert_upgrades_then_config(Variant::ImportBus, 5 + 63);
        assert_server_settings(
            Variant::ImportBus,
            &[
                ("redstone_controlled", 0, "Low signal"),
                ("fuzzy_mode", 1, "99%"),
            ],
            3,
        );
    }

    #[test]
    fn export_bus_adds_craft_only_and_scheduling_after_redstone_and_fuzzy() {
        assert_upgrades_then_config(Variant::ExportBus, 5 + 63);
        assert_server_settings(
            Variant::ExportBus,
            &[
                ("redstone_controlled", 0, "Low signal"),
                ("fuzzy_mode", 1, "99%"),
                ("craft_only", 5, "No"),
                ("scheduling_mode", 6, "Round robin"),
            ],
            3,
        );
    }

    #[test]
    fn storage_bus_toolbar_follows_storage_bus_screen_order() {
        assert_upgrades_then_config(Variant::StorageBus, 5 + 63);
        assert_server_settings(
            Variant::StorageBus,
            &[
                ("storage_filter", 4, "Extractable"),
                ("filter_on_extract", 7, "No"),
                ("fuzzy_mode", 1, "99%"),
                ("access", 3, "Read"),
            ],
            2,
        );
    }

    #[test]
    fn formation_plane_places_block_toggle_before_fuzzy_mode() {
        assert_upgrades_then_config(Variant::FormationPlane, 5 + 63);
        assert_server_settings(
            Variant::FormationPlane,
            &[("place_block", 7, "No"), ("fuzzy_mode", 1, "99%")],
            3,
        );
    }

    #[test]
    fn storage_level_emitter_syncs_redstone_crafting_and_fuzzy_in_screen_order() {
        assert_upgrades_then_config(Variant::StorageLevelEmitter, 1 + 1);
        assert_server_settings(
            Variant::StorageLevelEmitter,
            &[
                ("redstone_emitter", 0, "Low signal"),
                ("craft_via_redstone", 5, "No"),
                ("fuzzy_mode", 1, "99%"),
            ],
            7,
        );
        let mut state = State::open(
            Variant::StorageLevelEmitter,
            &open_extra(Variant::StorageLevelEmitter),
            None,
        )
        .unwrap();
        let [x, y, _, _] = state.button_rect(0);
        let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), 0, 6) else {
            panic!("expected setReportingValue");
        };
        assert_eq!(channel, "ae2:gui_action");
        let action = read_gui_action(&bytes);
        assert_eq!(action, (6, "setReportingValue".into(), Some("128".into())));
    }

    #[test]
    fn energy_level_emitter_has_only_the_redstone_emitter_setting() {
        assert_upgrades_then_config(Variant::EnergyLevelEmitter, 0);
        assert_server_settings(
            Variant::EnergyLevelEmitter,
            &[("redstone_emitter", 0, "Low signal")],
            7,
        );
        let mut state = State::open(
            Variant::EnergyLevelEmitter,
            &open_extra(Variant::EnergyLevelEmitter),
            None,
        )
        .unwrap();
        let [x, y, _, _] = state.button_rect(0);
        let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), 0, 6) else {
            panic!("expected setReportingValue");
        };
        assert_eq!(channel, "ae2:gui_action");
        let action = read_gui_action(&bytes);
        assert_eq!(action, (6, "setReportingValue".into(), Some("1024".into())));
    }

    #[test]
    fn pattern_provider_keeps_player_first_and_lock_mode_before_access_toggle() {
        let state = State::open(
            Variant::PatternProvider,
            &open_extra(Variant::PatternProvider),
            None,
        )
        .unwrap();
        // PatternProviderMenu: player inventory, then 9 pattern and 9 return slots.
        assert_eq!(state.before_player(), 0);
        assert_eq!(state.slot_count(), 9 + 9);
        assert_eq!(state.incoming_slot(0), Some(0));
        assert_eq!(state.incoming_slot(36), Some(300));
        assert_eq!(state.incoming_slot(53), Some(317));
        assert_eq!(state.incoming_slot(54), None);
        assert_server_settings(
            Variant::PatternProvider,
            &[
                ("blocking_mode", 3, "No"),
                ("lock_crafting_mode", 5, "Until pulse"),
                ("pattern_access_terminal", 4, "No"),
            ],
            0,
        );
    }

    #[test]
    fn interface_keeps_its_upgrade_before_player_and_opens_set_amount_per_config_slot() {
        let mut state =
            State::open(Variant::Interface, &open_extra(Variant::Interface), None).unwrap();
        // InterfaceMenu: one upgrade slot, player inventory, then 9 config and 9 storage slots.
        assert_eq!(state.before_player(), 1);
        assert_eq!(state.wire_slot_count(), 1 + 36 + 18);
        assert_eq!(state.incoming_slot(0), Some(300));
        assert_eq!(state.incoming_slot(1), Some(0));
        assert_eq!(state.incoming_slot(37), Some(301));
        assert_eq!(state.incoming_slot(54), Some(318));
        assert_eq!(state.incoming_slot(55), None);
        let update = gui_sync_update(5, &[(0, 0), (1, 1), (5, 1), (6, 0)]);
        assert!(
            state
                .payload(5, "ae2:", &update, |_, _| unreachable!())
                .unwrap()
        );
        let controls = state.configuration_controls();
        assert_eq!(controls.len(), 10);
        assert_eq!(controls[0].0, "fuzzy_mode");
        assert_eq!(controls[0].1, "fuzzy mode: 99%");
        for (index, (name, _, [x, y, _, _])) in controls.into_iter().enumerate().skip(1) {
            assert_eq!(name, format!("amount{index}"));
            let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), 0, 5) else {
                panic!("expected setAmount for config slot {index}");
            };
            assert_eq!(channel, "ae2:gui_action");
            let action = read_gui_action(&bytes);
            assert_eq!(
                action,
                (5, "setAmount".into(), Some((index - 1).to_string()))
            );
        }
        let foreign = gui_sync_update(5, &[(7, 1)]);
        assert!(
            state
                .payload(5, "ae2:", &foreign, |_, _| unreachable!())
                .is_err()
        );
    }

    #[test]
    fn cell_workbench_cycles_fuzzy_mode_through_its_client_action() {
        let mut state = State::open(
            Variant::CellWorkbench,
            &open_extra(Variant::CellWorkbench),
            None,
        )
        .unwrap();
        // CellWorkbenchMenu: cell slot, 8 pre-created upgrade slots, 63 partition slots.
        assert_eq!(state.before_player(), 1 + 8 + 63);
        assert_eq!(state.wire_slot_count(), 1 + 8 + 63 + 36);
        let update = gui_sync_update(3, &[(0, 0), (1, 1), (2, 1), (5, 1), (6, 0)]);
        assert!(
            state
                .payload(3, "ae2:", &update, |_, _| unreachable!())
                .unwrap()
        );
        let controls = state.configuration_controls();
        let names: Vec<&str> = controls.iter().map(|(name, _, _)| *name).collect();
        assert_eq!(names, ["fuzzy_mode", "copy_mode"]);
        assert_eq!(controls[0].1, "fuzzy mode: 99%");
        assert_eq!(controls[1].1, "copy mode: Keep on remove");
        let [x, y, _, _] = controls[0].2;
        for (button, next) in [(0, "\"PERCENT_75\""), (1, "\"IGNORE_ALL\"")] {
            let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), button, 3) else {
                panic!("expected setFuzzyMode");
            };
            assert_eq!(channel, "ae2:gui_action");
            let action = read_gui_action(&bytes);
            assert_eq!(action, (3, "setFuzzyMode".into(), Some(next.into())));
        }
        let actions: Vec<&str> = state.action_buttons().iter().map(|(a, _)| *a).collect();
        assert_eq!(actions, ["partition", "clear", "nextCopyMode"]);
        let foreign = gui_sync_update(3, &[(3, 1)]);
        assert!(
            state
                .payload(3, "ae2:", &foreign, |_, _| unreachable!())
                .is_err()
        );
    }

    /// `DataSynchronization.writeUpdate` for int fields, closed by `writeVarInt(-1)`.
    fn int_sync_update(window: i32, int_fields: &[(i16, i32)]) -> Vec<u8> {
        let mut fields = Writer::new();
        for &(id, value) in int_fields {
            fields.i16(id);
            fields.i32(value);
        }
        fields.varint(-1);
        let mut packet = Writer::new();
        packet.varint(window);
        packet.byte_array(&fields.data);
        packet.data
    }

    fn press(state: &mut State, action: &str, container_id: i32) -> Click {
        let index = state
            .action_buttons()
            .iter()
            .position(|(name, _)| *name == action)
            .unwrap_or_else(|| panic!("no {action} button"));
        let [x, y, _, _] = state.button_rect(index);
        state.click((x + 1.0, y + 1.0), 0, container_id)
    }

    fn typed(state: &mut State, text: &str) {
        state.amount_input.clear();
        state.push_text(text);
    }

    fn enter(state: &mut State, container_id: i32) -> Click {
        state.focused = true;
        state.key(KeyCode::Enter, container_id)
    }

    fn assert_returns_to_parent(click: Click) {
        let Click::Send(channel, bytes) = click else {
            panic!("Back must send SwitchGuisPacket.returnToParentMenu")
        };
        assert_eq!(channel, "ae2:switch_guis");
        assert_eq!(bytes, [0_u8]);
    }

    #[test]
    fn set_stock_amount_fills_the_synced_amount_and_caps_at_the_synced_limit() {
        let mut state = State::open(
            Variant::SetStockAmount,
            &open_extra(Variant::SetStockAmount),
            None,
        )
        .unwrap();
        assert_eq!(
            state.action_buttons(),
            &[("setStockAmount", "Set"), ("returnToParent", "Back")]
        );
        let update = int_sync_update(5, &[(1, 32), (2, 64)]);
        assert!(
            state
                .payload(5, "ae2:", &update, |_, _| unreachable!())
                .unwrap()
        );
        assert_eq!(state.amount_input, "32");
        assert_eq!(state.details.max_stock, Some(64));
        let sent = |click: Click| {
            let Click::Send(channel, bytes) = click else {
                panic!("expected the setStockAmount client action")
            };
            assert_eq!(channel, "ae2:gui_action");
            let (window, action, json) = read_gui_action(&bytes);
            assert_eq!((window, action.as_str()), (5, "setStockAmount"));
            json.unwrap()
        };
        assert_eq!(sent(press(&mut state, "setStockAmount", 5)), "32");
        // Minimum 0 clears the config slot; the number is sent as the Integer Gson writes.
        for (input, json) in [("0", "0"), ("007", "7"), ("64", "64"), ("=12", "12")] {
            typed(&mut state, input);
            assert_eq!(
                sent(press(&mut state, "setStockAmount", 5)),
                json,
                "{input}"
            );
            typed(&mut state, input);
            assert_eq!(sent(enter(&mut state, 5)), json, "{input} by Enter");
        }
        for input in ["", "=", "65", "4294967296"] {
            typed(&mut state, input);
            assert!(
                matches!(press(&mut state, "setStockAmount", 5), Click::Consumed),
                "{input:?}"
            );
            typed(&mut state, input);
            assert!(
                matches!(enter(&mut state, 5), Click::Consumed),
                "{input:?} by Enter"
            );
        }
        assert_returns_to_parent(press(&mut state, "returnToParent", 5));
        let foreign = int_sync_update(5, &[(2, 8), (3, 1)]);
        assert!(
            state
                .payload(5, "ae2:", &foreign, |_, _| unreachable!())
                .is_err()
        );
        assert_eq!(state.details.max_stock, Some(64));

        // Before the limit arrives the widget keeps Long.MAX_VALUE; getIntValue stops at int.
        let mut unsynced = State::open(
            Variant::SetStockAmount,
            &open_extra(Variant::SetStockAmount),
            None,
        )
        .unwrap();
        typed(&mut unsynced, "2147483647");
        assert_eq!(
            sent(press(&mut unsynced, "setStockAmount", 5)),
            "2147483647"
        );
        typed(&mut unsynced, "2147483648");
        assert!(matches!(
            press(&mut unsynced, "setStockAmount", 5),
            Click::Consumed
        ));
    }

    #[test]
    fn craft_amount_sends_only_positive_amounts_and_reads_equals_as_craft_missing() {
        let mut state = State::open(
            Variant::CraftAmount,
            &open_extra(Variant::CraftAmount),
            None,
        )
        .unwrap();
        let confirm = |click: Click| {
            let Click::Send(channel, bytes) = click else {
                panic!("expected ConfirmAutoCraftPacket")
            };
            assert_eq!(channel, CONFIRM_AUTO_CRAFT_CHANNEL);
            let mut reader = Reader::new(&bytes);
            let fields = (
                reader.i32().unwrap(),
                reader.bool().unwrap(),
                reader.bool().unwrap(),
            );
            assert_eq!(reader.remaining(), 0);
            fields
        };
        assert_eq!(state.action_buttons()[0], ("confirm", "Next"));
        assert_eq!(confirm(press(&mut state, "confirm", 3)), (1, false, false));
        typed(&mut state, "64");
        assert_eq!(confirm(press(&mut state, "confirm", 3)), (64, false, false));
        typed(&mut state, "=64");
        assert_eq!(confirm(press(&mut state, "confirm", 3)), (64, true, false));
        typed(&mut state, "=64");
        assert_eq!(confirm(enter(&mut state, 3)), (64, true, false));
        typed(&mut state, "6=4");
        assert_eq!(state.amount_input, "64");
        for input in ["", "0", "=", "=0", "2147483648"] {
            typed(&mut state, input);
            assert!(
                matches!(press(&mut state, "confirm", 3), Click::Consumed),
                "{input:?}"
            );
            typed(&mut state, input);
            assert!(
                matches!(enter(&mut state, 3), Click::Consumed),
                "{input:?} by Enter"
            );
        }
        // Shift on the Java screen labels the button Start and starts the job right away.
        typed(&mut state, "5");
        assert!(matches!(press(&mut state, "autoStart", 3), Click::Consumed));
        assert_eq!(state.action_buttons()[0], ("confirm", "Start"));
        assert_eq!(confirm(press(&mut state, "confirm", 3)), (5, false, true));
        assert_returns_to_parent(press(&mut state, "returnToParent", 3));
    }

    /// `CraftingStatusPacket`: int container id, then `CraftingStatus.write`.
    fn crafting_status(
        window: i32,
        full: bool,
        rows: &[(i64, i64, i64, i64, Option<i32>)],
        suspended: bool,
    ) -> Vec<u8> {
        let mut w = Writer::new();
        w.i32(window);
        w.bool(full);
        w.varlong(100);
        w.varlong(8);
        w.varlong(16);
        w.varint(rows.len() as i32);
        for &(serial, active, stored, pending, item_id) in rows {
            w.varlong(serial);
            w.varlong(active);
            w.varlong(stored);
            w.varlong(pending);
            w.bool(item_id.is_some());
            if let Some(id) = item_id {
                w.varint(0);
                item(&mut w, id);
            }
        }
        w.bool(suspended);
        w.data
    }

    #[test]
    fn crafting_cpu_merges_rows_like_the_java_screen_and_toggles_cpu_selection() {
        let mut state = State::open(
            Variant::CraftingCpu,
            &open_extra(Variant::CraftingCpu),
            None,
        )
        .unwrap();
        assert!(matches!(
            press(&mut state, "cancelCrafting", 6),
            Click::Consumed
        ));
        assert!(matches!(
            press(&mut state, "toggleScheduling", 6),
            Click::Consumed
        ));
        let rows = |state: &State| -> Vec<i32> {
            state
                .crafting_rows()
                .map(|entry| entry.key.as_ref().unwrap().item.as_ref().unwrap().item)
                .collect()
        };
        let full = crafting_status(
            6,
            true,
            &[
                (1, 2, 0, 0, Some(11)),
                (2, 5, 1, 0, Some(12)),
                (3, 2, 0, 0, Some(13)),
                (4, 0, 9, 0, Some(14)),
            ],
            false,
        );
        assert!(
            !state
                .payload(7, CRAFTING_STATUS_CHANNEL, &full, item_key)
                .unwrap()
        );
        assert!(
            state
                .payload(6, CRAFTING_STATUS_CHANNEL, &full, item_key)
                .unwrap()
        );
        // Active + pending, then stored, both descending; serials 1 and 3 tie in packet order.
        assert_eq!(rows(&state), [12, 11, 13, 14]);
        assert_eq!(
            state.action_buttons(),
            &[
                ("cancelCrafting", "Cancel"),
                ("toggleScheduling", "Suspend")
            ]
        );

        let update = crafting_status(
            6,
            false,
            &[
                (3, 1, 0, 1, None),
                (1, 2, 0, 0, None),
                (9, 4, 0, 0, None),
                (2, 5, 1, 0, Some(99)),
                (4, 0, 0, 0, None),
                (5, 0, 3, 0, Some(15)),
            ],
            true,
        );
        assert!(
            state
                .payload(6, CRAFTING_STATUS_CHANNEL, &update, item_key)
                .unwrap()
        );
        // Ties keep their previous rows, a known row keeps its key, an unknown keyless row and an
        // all-zero row are dropped, and a new row joins at the end before the sort.
        assert_eq!(rows(&state), [12, 11, 13, 15]);
        assert!(!state.details.crafting.contains_key(&9));
        assert_eq!(state.status_entries, 4);
        assert_eq!(state.details.crafting[&3].pending, 1);
        assert_eq!(
            state.action_buttons(),
            &[("cancelCrafting", "Cancel"), ("toggleScheduling", "Resume")]
        );
        for action in ["cancelCrafting", "toggleScheduling"] {
            let Click::Send(channel, bytes) = press(&mut state, action, 6) else {
                panic!("{action} must reach the server")
            };
            assert_eq!(channel, "ae2:gui_action");
            assert_eq!(read_gui_action(&bytes), (6, action.to_string(), None));
        }

        let mut fields = Writer::new();
        fields.i16(0);
        fields.i16(2);
        fields.i16(1);
        fields.bool(true);
        fields.varint(-1);
        let mut packet = Writer::new();
        packet.varint(6);
        packet.byte_array(&fields.data);
        assert!(state.payload(6, "ae2:", &packet.data, item_key).unwrap());
        assert!(state.details.cant_store);
        let controls = state.configuration_controls();
        assert_eq!(controls.len(), 1);
        let (setting, label, [x, y, _, _]) = &controls[0];
        assert_eq!(*setting, "crafting_scheduling_mode");
        assert_eq!(label, "crafting scheduling mode: Machines only");
        for (button, backwards) in [(0, false), (1, true)] {
            let Click::Send(channel, bytes) = state.click((x + 1.0, y + 1.0), button, 6) else {
                panic!("the CPU selection mode must send a ConfigButtonPacket")
            };
            assert_eq!(channel, "ae2:config_button");
            let mut reader = Reader::new(&bytes);
            assert_eq!(reader.string(32767).unwrap(), "crafting_scheduling_mode");
            assert_eq!(reader.bool().unwrap(), backwards);
            assert_eq!(reader.remaining(), 0);
        }
        let terminal_status = State::open(
            Variant::CraftingStatus,
            &open_extra(Variant::CraftingStatus),
            None,
        )
        .unwrap();
        assert!(terminal_status.configuration_controls().is_empty());

        let finished = crafting_status(6, true, &[], false);
        assert!(
            state
                .payload(6, CRAFTING_STATUS_CHANNEL, &finished, item_key)
                .unwrap()
        );
        assert!(rows(&state).is_empty());
        let job_buttons: Vec<bool> = state
            .nodes((0.0, 0.0))
            .iter()
            .filter(|node| {
                node.id.ends_with("-cancelCrafting") || node.id.ends_with("-toggleScheduling")
            })
            .map(|node| node.enabled)
            .collect();
        assert_eq!(job_buttons, [false, false]);
    }

    #[test]
    fn network_status_menus_decode_the_grid_report_and_export_without_arguments() {
        for variant in [Variant::NetworkStatus, Variant::ControllerNetworkStatus] {
            let id = variant.id();
            let mut state = State::open(variant, &open_extra(variant), None).unwrap();
            let mut w = Writer::new();
            w.f64(12.5);
            w.f64(3.25);
            w.f64(800.0);
            w.f64(1600.0);
            w.f64(0.75);
            w.varint(17);
            w.varint(2);
            for (item_id, missing_channel, idle, generation, count) in
                [(21, false, 0.5, 0.0, 4), (22, true, 2.0, 40.0, 1)]
            {
                item(&mut w, item_id);
                w.bool(missing_channel);
                w.f64(idle);
                w.f64(generation);
                w.varint(count);
            }
            assert!(
                state
                    .payload(4, NETWORK_STATUS_CHANNEL, &w.data, item_key)
                    .unwrap(),
                "{id}"
            );
            assert_eq!(
                (
                    state.details.power_in,
                    state.details.power_usage,
                    state.stored_power,
                    state.max_power,
                    state.details.channel_power,
                    state.details.channels,
                ),
                (12.5, 3.25, 800.0, 1600.0, 0.75, 17),
                "{id}"
            );
            let groups: Vec<(i32, bool, f64, f64, i32)> = state
                .network_groups
                .iter()
                .map(|group| {
                    (
                        group.display.as_ref().unwrap().item.as_ref().unwrap().item,
                        group.missing_channel,
                        group.idle_power,
                        group.generation,
                        group.count,
                    )
                })
                .collect();
            assert_eq!(
                groups,
                [(21, false, 0.5, 0.0, 4), (22, true, 2.0, 40.0, 1)],
                "{id}"
            );
            assert!(!state.detail_rows()[0].contains("No channel"), "{id}");
            assert!(state.detail_rows()[1].contains("No channel"), "{id}");

            let mut longer = w.data.clone();
            longer.push(0);
            for damaged in [&w.data[..w.data.len() - 1], longer.as_slice()] {
                assert!(
                    state
                        .payload(4, NETWORK_STATUS_CHANNEL, damaged, item_key)
                        .is_err(),
                    "{id}"
                );
            }
            assert_eq!(state.details.channels, 17, "{id}");
            assert_eq!(state.network_groups.len(), 2, "{id}");

            let Click::Send(channel, bytes) = press(&mut state, "export_grid", 4) else {
                panic!("{id}: Export Grid must reach the server")
            };
            assert_eq!(channel, "ae2:gui_action");
            assert_eq!(
                read_gui_action(&bytes),
                (4, "export_grid".to_string(), None)
            );
        }
    }

    #[test]
    fn ae2_craft_amount_uses_inaccessible_result_and_number_widget_bounds() {
        // CraftAmountMenu, CraftAmountScreen and craft_amount.json.
        let mut extra = Writer::new();
        extra.string("appeng.menu.locator.PartLocator");
        extra.i64(pack_block_pos([-5, 64, 12]));
        extra.varint(3);
        extra.bool(true);
        let variant = Variant::CraftAmount;
        let mut state = State::open(variant, &extra.data, None).unwrap();
        assert!(state.from_submenu);
        for end in 1..extra.data.len() {
            assert!(State::open(variant, &extra.data[..end], None).is_err(), "{end}");
        }
        extra.u8(0);
        assert!(State::open(variant, &extra.data, None).is_err());

        assert_eq!(variant.size(), (176.0, 107.0));
        assert!(state.hides_inventory());
        assert_eq!(state.wire_slot_count(), 1);
        assert_eq!(state.incoming_slot(0), Some(300));
        assert_eq!(state.incoming_slot(1), None);
        assert_eq!(state.slot_position(300), Some((23.0, 53.0)));
        assert!(state.slot_locked(300));

        let nodes = state.nodes((0.0, 0.0));
        let next = nodes.iter().find(|node| node.id.ends_with("-confirm")).unwrap();
        assert_eq!(next.rect, [120.0, 51.0, 38.0, 20.0]);
        assert!(next.enabled);
        let field = nodes.iter().find(|node| node.id.ends_with("-amount")).unwrap();
        assert_eq!(field.rect, [48.0, 55.0, 66.0, 12.0]);
        assert!(matches!(state.click((49.0, 56.0), 0, 6), Click::Consumed));
        assert!(state.focused);
        typed(&mut state, "=0");
        let nodes = state.nodes((0.0, 0.0));
        assert!(nodes.iter().any(|node| node.id.ends_with("-confirm") && !node.enabled));
        assert!(matches!(state.click((121.0, 52.0), 0, 6), Click::Consumed));

        typed(&mut state, "=257");
        let Click::Send(CONFIRM_AUTO_CRAFT_CHANNEL, bytes) = state.click((121.0, 52.0), 0, 6)
        else {
            panic!("Next must send ConfirmAutoCraftPacket");
        };
        assert_eq!(bytes, [0, 0, 1, 1, 1, 0]);
        assert!(state.contains_extension((153.0, -4.0)));
        assert_returns_to_parent(state.click((153.0, -4.0), 0, 6));
    }
}
