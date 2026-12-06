//! Client screens for menus whose control data or slot order differs from vanilla.

use super::{Game, Screen};
use horizon_client::widgets::{Kind, Node};
use horizon_client::{hud::HudBatch, items::ItemStack, menu::Input, text::Text};
use horizon_core::random::RandomSource;
use horizon_protocol::{
    Result,
    buf::{Codec, Reader, Writer, unpack_block_pos},
    item::{decode_slot_767, skip_component_patch_767},
    packets::{configuration::CustomPayload, play},
};
use horizon_world::nbt::Tag;
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

mod ae2;
mod ae2_extra;
mod ae2_item_menus;
mod ae2_machines;
mod ae2_network_machines;
mod ae2_processing;
mod apotheosis;
mod arcane_anvil;
mod cbc_fuzes;
mod computercraft;
mod create_bridge;
mod create_menus;
mod equipment_menus;
mod farmers_delight;
mod magic_tech_menus;
mod screen_background;
mod server_sync;
mod standard;
mod storage_bridge;
mod storage_menus;
mod supplementaries;
mod waystones;

pub(super) use equipment_menus::{own_slot_id, own_slot_index};
pub(in crate::game) use magic_tech_menus::RegistryGlobals as MenuRegistryGlobals;
pub(in crate::game) use server_sync::ServerSync;
pub(super) use waystones::Globals as WaystonesGlobals;

fn apply_storage_link(state: &mut storage_menus::State, tag: &Tag) {
    if let (Some(Tag::IntArray(pos)), Some(Tag::String(dimension))) =
        (tag.get("pos"), tag.get("dimension"))
        && pos.len() == 3
    {
        state.set_linked_controller([pos[0], pos[1], pos[2]], &dimension.to_string_lossy());
    }
}

pub(super) enum Menu {
    Storage(ae2::State),
    Ae2Machine(ae2_machines::State),
    Ae2Extra(ae2_extra::State),
    Cooking(farmers_delight::State, Option<[i32; 3]>),
    Reforging(apotheosis::State),
    ArcaneAnvil,
    CbcFuze(cbc_fuzes::State),
    Supplementaries(supplementaries::State),
    Waystones(waystones::State),
    Standard(standard::State),
    Create(create_menus::State),
    ComputerCraft(computercraft::State),
    StorageMenu(storage_menus::State),
    Equipment(equipment_menus::State),
    MagicTech(magic_tech_menus::State),
}

impl Menu {
    pub(super) fn bind_elephant(&mut self, entity: i32, chested: bool) {
        if let Self::Standard(state) = self {
            state.bind_elephant(entity, chested);
        }
    }

    pub(super) fn sync_elephant_chested(&mut self, entity: i32, chested: bool) {
        if let Self::Standard(state) = self {
            state.sync_elephant_chested(entity, chested);
        }
    }

    pub(super) fn filter_slots(&self, slots: &mut Vec<usize>, items: &[Option<ItemStack>]) {
        match self {
            Self::Ae2Machine(state) => {
                if let Some(data) = state.processing() {
                    slots.retain(|&slot| data.slot_active(slot, items));
                }
            }
            Self::Standard(state) => slots.retain(|&slot| state.slot_active(slot)),
            Self::ComputerCraft(state) => state.filter_slots(slots),
            Self::StorageMenu(state) => state.filter_slots(slots),
            Self::Equipment(state) => state.filter_slots(slots),
            Self::MagicTech(state) => state.filter_slots(slots),
            _ => {}
        }
    }

    pub(super) fn context_target(&self) -> Option<[i32; 3]> {
        match self {
            Self::Standard(state) => state.context_target(),
            Self::Create(state) => state.context_target(),
            Self::StorageMenu(state) => state.context_target(),
            Self::Equipment(state) => state.backpack_block_pos(),
            Self::MagicTech(state) => state.context_target(),
            _ => None,
        }
    }

    fn terminal(&self) -> Option<&ae2::State> {
        match self {
            Self::Storage(state) => Some(state),
            Self::Ae2Extra(state) => state.terminal.as_ref(),
            _ => None,
        }
    }

    fn terminal_mut(&mut self) -> Option<&mut ae2::State> {
        match self {
            Self::Storage(state) => Some(state),
            Self::Ae2Extra(state) => state.terminal.as_mut(),
            _ => None,
        }
    }

    pub(super) fn open(
        id: &str,
        target: Option<[i32; 3]>,
        extra: &[u8],
        toolbox: Option<usize>,
    ) -> Option<Self> {
        if let Some(variant) = ae2::Variant::from_id(id) {
            return Some(Self::Storage(ae2::State::new(variant, extra, toolbox)));
        }
        if let Some(kind) = ae2_machines::Kind::from_id(id) {
            return ae2_machines::State::open(kind, extra)
                .map(|state| Self::Ae2Machine(state.with_toolbox(toolbox)));
        }
        if let Some(variant) = ae2_extra::Variant::from_id(id) {
            return ae2_extra::State::open(variant, extra, toolbox)
                .ok()
                .map(Self::Ae2Extra);
        }
        if let Some(fuze) = cbc_fuzes::Fuze::from_id(id) {
            return cbc_fuzes::State::open(fuze, extra).map(Self::CbcFuze);
        }
        if let Some(state) = supplementaries::State::open(id, extra) {
            return Some(Self::Supplementaries(state));
        }
        if waystones::is_menu(id) {
            return waystones::State::open(id, extra).ok().map(Self::Waystones);
        }
        if let Some(res) = standard::State::open(id, extra) {
            return res.ok().map(Self::Standard);
        }
        if let Some(res) = create_menus::State::open(id, extra) {
            return res.ok().map(Self::Create);
        }
        if let Some(res) = computercraft::State::open(id, extra) {
            return res.ok().map(Self::ComputerCraft);
        }
        if let Some(res) = storage_menus::State::open(id, extra) {
            return res.ok().map(Self::StorageMenu);
        }
        if let Some(res) = equipment_menus::State::open(id, extra) {
            return res.ok().map(Self::Equipment);
        }
        if let Some(res) = magic_tech_menus::State::open(id, extra) {
            return res.ok().map(Self::MagicTech);
        }
        Some(match id {
            farmers_delight::ID => Self::Cooking(Default::default(), target),
            apotheosis::ID => Self::Reforging(Default::default()),
            arcane_anvil::ID => Self::ArcaneAnvil,
            _ => return None,
        })
    }

    pub(super) fn own_slots(id: &str) -> Option<usize> {
        if let Some(variant) = ae2::Variant::from_id(id) {
            return Some(variant.base_slots());
        }
        if let Some(kind) = ae2_machines::Kind::from_id(id) {
            return Some(kind.own_slots());
        }
        if let Some(variant) = ae2_extra::Variant::from_id(id) {
            return Some(
                ae2_extra::State::open(variant, &[], None)
                    .ok()?
                    .slot_count(),
            );
        }
        if cbc_fuzes::Fuze::from_id(id).is_some() {
            return Some(0);
        }
        if let Some(spec) = standard::find_spec(id) {
            return Some(spec.own_slots);
        }
        if let Some(variant) = create_menus::Variant::from_id(id) {
            return Some(variant.own_slots());
        }
        if let Some(variant) = computercraft::Variant::from_id(id) {
            return Some(variant.own_slots());
        }
        if let Some(variant) = storage_menus::Variant::from_id(id) {
            return Some(variant.own_slots());
        }
        if id == waystones::MODIFIERS_ID {
            return Some(waystones::MODIFIER_SLOTS);
        }
        if waystones::is_menu(id) {
            return Some(0);
        }
        if let Some(variant) = magic_tech_menus::Variant::from_id(id) {
            return Some(variant.base_own_slots());
        }
        Some(match id {
            farmers_delight::ID => farmers_delight::OWN_SLOTS,
            apotheosis::ID => apotheosis::OWN_SLOTS,
            arcane_anvil::ID => arcane_anvil::OWN_SLOTS,
            _ => return None,
        })
    }

    pub(super) fn server_slot(id: &str, slot: usize) -> Option<usize> {
        if cbc_fuzes::Fuze::from_id(id).is_some() {
            return None;
        }
        if let Some(kind) = ae2_machines::Kind::from_id(id) {
            return match kind {
                ae2_machines::Kind::VibrationChamber => {
                    ae2_network_machines::VibrationChamber::default().wire_slot(slot)
                }
                ae2_machines::Kind::Processing(kind) => {
                    ae2_processing::Processing::new(kind).wire_slot(slot)
                }
                _ if kind.has_inventory() => Self::map_slot(kind.own_slots(), slot, true),
                _ => None,
            };
        }
        Self::map_slot(
            Self::own_slots(id)?,
            slot,
            ae2::Variant::from_id(id).is_some(),
        )
    }

    fn map_slot(own: usize, slot: usize, hotbar_first: bool) -> Option<usize> {
        let player = slot.saturating_sub(own);
        if slot < own {
            Some(own_slot_id(slot))
        } else if player >= 36 {
            None
        } else if hotbar_first {
            Some(player)
        } else {
            Some((player + 9) % 36)
        }
    }

    pub(super) fn slot_count(&self) -> usize {
        match self {
            Self::Storage(state) => state.slot_count(),
            Self::Ae2Machine(state) => state.slot_count(),
            Self::Ae2Extra(state) => state.slot_count(),
            Self::Cooking(..) => farmers_delight::OWN_SLOTS,
            Self::Reforging(_) => apotheosis::OWN_SLOTS,
            Self::ArcaneAnvil => arcane_anvil::OWN_SLOTS,
            Self::CbcFuze(_) => 0,
            Self::Supplementaries(state) => state.slot_count(),
            Self::Waystones(state) => state.slot_count(),
            Self::Standard(state) => state.slot_count(),
            Self::Create(state) => state.slot_count(),
            Self::ComputerCraft(state) => state.slot_count(),
            Self::StorageMenu(state) => state.slot_count(),
            Self::Equipment(state) => state.slot_count(),
            Self::MagicTech(state) => state.slot_count(),
        }
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        match self {
            Self::Ae2Extra(state) => state.wire_slot_count(),
            Self::Supplementaries(state) => state.wire_slots() + 36,
            Self::Waystones(state) => {
                if state.slot_count() > 0 {
                    state.slot_count() + 36
                } else {
                    0
                }
            }
            Self::Standard(state) => state.wire_slot_count(),
            Self::Create(state) => state.wire_slot_count(),
            Self::ComputerCraft(state) => state.wire_slot_count(),
            Self::StorageMenu(state) => state.wire_slot_count(),
            Self::Equipment(state) => state.wire_slot_count(),
            Self::MagicTech(state) => state.wire_slot_count(),
            Self::CbcFuze(_) => 0,
            _ => self.slot_count() + 36,
        }
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match self {
            Self::Storage(state) => state.sync_contents_count(count),
            Self::Ae2Machine(state) => state.sync_contents_count(count),
            Self::Ae2Extra(state) => state.sync_contents_count(count),
            Self::Standard(state) => state.sync_contents_count(count),
            Self::Equipment(state) => state.sync_contents_count(count),
            Self::MagicTech(state) => state.sync_contents_count(count),
            _ => None,
        }
    }

    pub(super) fn set_toolbox_slot(&mut self, slot: Option<usize>) {
        match self {
            Self::Storage(state) => state.set_toolbox_slot(slot),
            Self::Ae2Machine(state) => state.set_toolbox_slot(slot),
            Self::Ae2Extra(state) => {
                state.toolbox_slot = slot;
            }
            _ => {}
        }
    }

    pub(super) fn incoming_slot(&self, id: &str, wire_slot: usize) -> Option<usize> {
        match self {
            Self::Storage(state) => Self::map_slot(state.slot_count(), wire_slot, true),
            Self::Ae2Machine(state) => {
                if let Some(data) = state.processing() {
                    data.wire_slot(wire_slot)
                } else if let Some(data) = state.vibration_chamber() {
                    data.wire_slot(wire_slot)
                } else {
                    Self::server_slot(id, wire_slot)
                }
            }
            Self::Ae2Extra(state) => state.incoming_slot(wire_slot),
            Self::Supplementaries(state) => {
                let wire_own = state.wire_slots();
                if (state.slot_count()..wire_own).contains(&wire_slot) {
                    None
                } else {
                    Self::map_slot(wire_own, wire_slot, false)
                }
            }
            Self::Waystones(state) => state.incoming_slot(wire_slot),
            Self::Standard(state) => state.incoming_slot(wire_slot),
            Self::Create(state) => state.incoming_slot(wire_slot),
            Self::ComputerCraft(state) => state.incoming_slot(wire_slot),
            Self::StorageMenu(state) => state.incoming_slot(wire_slot),
            Self::Equipment(state) => state.incoming_slot(wire_slot),
            Self::MagicTech(state) => state.incoming_slot(wire_slot),
            _ => Self::server_slot(id, wire_slot),
        }
    }

    pub(super) fn outgoing_slot(&self, id: &str, internal: usize) -> Option<usize> {
        let total = self.wire_slot_count();
        (0..total).find(|&wire| self.incoming_slot(id, wire) == Some(internal))
    }

    pub(super) fn slot_locked(&self, internal: usize) -> bool {
        match self {
            Self::Storage(state) => state.slot_locked(internal),
            Self::Ae2Machine(state) => state.slot_locked(internal),
            Self::Ae2Extra(state) => state.slot_locked(internal),
            Self::StorageMenu(state) => state.slot_locked(internal),
            Self::Equipment(state) => state.slot_locked(internal),
            _ => false,
        }
    }

    fn hides_inventory(&self) -> bool {
        match self {
            Self::CbcFuze(_) => true,
            Self::Ae2Machine(state) => !state.kind().has_inventory(),
            Self::Ae2Extra(state) => state.hides_inventory(),
            Self::Waystones(state) => state.hides_inventory(),
            Self::Standard(state) => state.hides_player_inventory(),
            Self::Create(state) => state.hides_inventory(),
            Self::ComputerCraft(state) => state.hides_inventory(),
            Self::StorageMenu(state) => state.hides_inventory(),
            Self::Equipment(state) => state.hides_inventory(),
            _ => false,
        }
    }

    fn processing_move_region(&self, id: &str, local: usize) -> ae2::Click {
        if self.slot_locked(local) {
            return ae2::Click::Consumed;
        }
        self.outgoing_slot(id, local)
            .map_or(ae2::Click::Ignored, ae2_processing::move_region)
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        match self {
            Self::Storage(_)
            | Self::Ae2Machine(_)
            | Self::Ae2Extra(_)
            | Self::ArcaneAnvil
            | Self::Supplementaries(_)
            | Self::Waystones(_) => {}
            Self::Cooking(state, _) => state.set_data(index, value),
            Self::Reforging(state) => state.set_data(index, value),
            Self::CbcFuze(state) => state.set_data(index, value),
            Self::Standard(state) => state.set_data(index.max(0) as usize, value),
            Self::Create(state) => state.set_data(index, value),
            Self::ComputerCraft(state) => state.set_data(index, value),
            Self::StorageMenu(state) => state.set_data(index, value),
            Self::Equipment(_) => {}
            Self::MagicTech(state) => state.set_data(index, value),
        }
    }

    fn size(&self) -> (f32, f32) {
        match self {
            Self::Storage(state) => state.size(),
            Self::Ae2Machine(state) => state.size(),
            Self::Ae2Extra(state) => state.variant.size(),
            Self::Cooking(..) => farmers_delight::SIZE,
            Self::Reforging(_) => apotheosis::SIZE,
            Self::ArcaneAnvil => arcane_anvil::SIZE,
            Self::CbcFuze(_) => cbc_fuzes::SIZE,
            Self::Supplementaries(_) => supplementaries::SIZE,
            Self::Waystones(state) => state.size(),
            Self::Standard(state) => state.size(),
            Self::Create(state) => state.variant.size(),
            Self::ComputerCraft(state) => state.variant.size(),
            Self::StorageMenu(state) => state.variant.size(),
            Self::Equipment(state) => state.variant.size(),
            Self::MagicTech(state) => state.variant.size(),
        }
    }

    fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        match self {
            Self::Storage(state) => state.slot_position(slot),
            Self::Ae2Machine(state) => state.slot_position(slot),
            Self::Ae2Extra(state) => state.slot_position(slot),
            Self::Cooking(..) => farmers_delight::slot_position(slot),
            Self::Reforging(_) => apotheosis::slot_position(slot),
            Self::ArcaneAnvil => arcane_anvil::slot_position(slot),
            Self::CbcFuze(_) => None,
            Self::Supplementaries(state) => state.slot_position(slot),
            Self::Waystones(state) => state.slot_position(slot),
            Self::Standard(state) => state.slot_position(slot),
            Self::Create(state) => state.slot_position(slot),
            Self::ComputerCraft(state) => state.slot_position(slot),
            Self::StorageMenu(state) => state.slot_position(slot),
            Self::Equipment(state) => state.slot_position(slot),
            Self::MagicTech(state) => state.slot_position(slot),
        }
    }
}

pub(super) fn advanced_open(data: &[u8]) -> Result<(play::OpenScreen, &[u8])> {
    let mut reader = Reader::new(data);
    let container = reader.varint()?;
    let menu = reader.varint()?;
    let title = reader.nbt()?;
    let extra = reader.count(reader.remaining())?;
    let extra = reader.bytes(extra)?;
    if reader.remaining() != 0 {
        return Err(horizon_protocol::Error::new(
            "trailing advanced screen data",
        ));
    }
    Ok((
        play::OpenScreen {
            container,
            menu,
            title,
        },
        extra,
    ))
}

pub(super) fn block_position(extra: &[u8]) -> Option<[i32; 3]> {
    if let Ok(encoded) = <[u8; 8]>::try_from(extra) {
        return Some(unpack_block_pos(i64::from_be_bytes(encoded)));
    }
    let mut reader = Reader::new(extra);
    match reader.string(256).ok()?.as_str() {
        "appeng.menu.locator.BlockEntityLocator" | "appeng.menu.locator.PartLocator" => {
            Some(unpack_block_pos(reader.i64().ok()?))
        }
        _ => None,
    }
}

pub(super) fn advanced_data(data: &[u8]) -> Result<(i32, i32, i32)> {
    let mut reader = Reader::new(data);
    let parsed = (
        i32::from(reader.u8()?),
        i32::from(reader.i16()?),
        reader.varint()?,
    );
    if reader.remaining() != 0 {
        return Err(horizon_protocol::Error::new("trailing advanced menu data"));
    }
    Ok(parsed)
}

pub(super) fn cable_bus_parts(tag: &Tag) -> Option<u8> {
    let Tag::ByteArray(update) = tag.get("#upd")? else {
        return None;
    };
    update.first().copied().map(|mask| mask & 0x7f)
}

/// The part mask is available even when the exported empty bus has no outline.
pub(super) fn cable_bus_outline(mask: u8) -> Vec<[f64; 6]> {
    let mut boxes = Vec::with_capacity(mask.count_ones() as usize);
    for (face, axis) in [1, 1, 2, 2, 0, 0].into_iter().enumerate() {
        if (mask & (1 << face)) != 0 {
            let mut panel = [0.125, 0.125, 0.125, 0.875, 0.875, 0.875];
            if face % 2 == 0 {
                panel[axis] = 0.0;
                panel[axis + 3] = 0.1875;
            } else {
                panel[axis] = 0.8125;
                panel[axis + 3] = 1.0;
            }
            boxes.push(panel);
        }
    }
    if mask & (1 << 6) != 0 {
        boxes.push([0.375, 0.375, 0.375, 0.625, 0.625, 0.625]);
    }
    boxes
}

impl Game<'_> {
    fn menu_component_value(stack: &ItemStack, name: &str) -> Option<Vec<u8>> {
        let patch = horizon_protocol::item::WirePatch::original_767(&stack.wire_patch()?)?;
        horizon_protocol::item::component_bytes_767(&patch, name)
            .ok()
            .flatten()
    }

    pub(super) fn sync_backpack_layout(&mut self) {
        let host = match self.mod_menu() {
            Some(Menu::Equipment(state)) => state.backpack_host_slot(),
            _ => None,
        };
        if host.is_none() {
            self.sync_nested_backpack_host();
        }
        let stack = match host {
            Some(504) => self.offhand.as_ref(),
            Some(slot @ 500..=503) => self.armor.get(slot - 500).and_then(Option::as_ref),
            Some(slot) => self.inventory.get(slot).and_then(Option::as_ref),
            None => None,
        };
        let Some(stack) = stack else {
            return;
        };
        let read_int = |name| {
            let bytes = Self::menu_component_value(stack, name)?;
            let mut reader = Reader::new(&bytes);
            let value = reader.i32().ok()?;
            (reader.remaining() == 0).then_some(value)
        };
        let inventory = read_int("sophisticatedcore:number_of_inventory_slots")
            .and_then(|v| usize::try_from(v).ok());
        let upgrades = read_int("sophisticatedcore:number_of_upgrade_slots")
            .and_then(|v| usize::try_from(v).ok());
        let columns =
            read_int("sophisticatedbackpacks:columns_taken").and_then(|v| usize::try_from(v).ok());
        let tab = read_int("sophisticatedcore:open_tab_id");
        let sort =
            Self::menu_component_value(stack, "sophisticatedcore:sort_by").and_then(|bytes| {
                let mut reader = Reader::new(&bytes);
                let sort = usize::try_from(reader.varint().ok()?).ok()?;
                (reader.remaining() == 0).then_some(sort)
            });
        let item = stack.item.to_string();
        let uuid =
            Self::menu_component_value(stack, "sophisticatedcore:storage_uuid").and_then(|bytes| {
                let mut reader = Reader::new(&bytes);
                let uuid = reader.uuid().ok()?;
                (reader.remaining() == 0).then_some(uuid)
            });
        if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
            state.set_backpack_item_layout(&item, inventory, upgrades, columns);
            state.set_backpack_preferences(tab, sort);
            if let Some(uuid) = uuid {
                if let Err(error) = state.set_backpack_contents_uuid(uuid) {
                    log::debug!("Backpack contents context: {error}");
                }
            }
        }
    }

    fn sync_pipez_context(&mut self) {
        if self.remote_menu_type() != Some("pipez:extract") {
            return;
        }
        let Some(pos) = self.remote.as_ref().and_then(|remote| remote.menu_target) else {
            return;
        };
        let block = self
            .res
            .facts()
            .get(self.world.block(pos[0], pos[1], pos[2]))
            .name
            .clone();
        let mekanism = self
            .remote
            .as_ref()
            .and_then(|remote| {
                remote
                    .builtin
                    .get("minecraft:item")?
                    .id("mekanism:ingot_osmium")
            })
            .is_some();
        let components = self
            .mod_menu_slots()
            .first()
            .and_then(Option::as_ref)
            .map(|stack| {
                magic_tech_menus::pipe_types_for_block(&block, mekanism)
                    .iter()
                    .filter_map(|name| {
                        Self::menu_component_value(stack, name)
                            .map(|value| ((*name).to_owned(), value))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
            if let Err(error) = state.pipez_components(&block, &components, mekanism) {
                log::debug!("Pipez upgrade settings: {error}");
            }
        }
    }

    fn sync_create_context(&mut self) {
        let reference = match self.mod_menu() {
            Some(Menu::Create(state)) => state.attribute_reference_slot(),
            _ => return,
        };
        let stack = reference
            .and_then(own_slot_index)
            .and_then(|index| self.mod_menu_slots().get(index))
            .cloned()
            .flatten();
        let resource = stack
            .as_ref()
            .map(|stack| stack.item.to_string())
            .unwrap_or_default();
        let tags = self
            .res
            .items()
            .item_tags
            .iter()
            .filter(|(_, items)| items.contains(&resource))
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        let network = self.to_network(&stack);
        let mut encoded = Writer::new();
        horizon_protocol::item::DelimitedSlot::write(&network, &mut encoded);
        let network = horizon_protocol::item::DelimitedSlot::read(&mut Reader::new(&encoded.data))
            .ok()
            .flatten();
        let mut menu = self
            .remote
            .as_mut()
            .and_then(|remote| remote.mod_menu.take());
        if let Some(Menu::Create(state)) = menu.as_mut() {
            if let Err(error) = state.resolve_attributes(|registry, id| {
                let remote = self.remote.as_ref()?;
                remote
                    .registries
                    .name(registry, id)
                    .or_else(|| remote.builtin.get(registry)?.name(id))
                    .map(str::to_owned)
            }) {
                log::debug!("Create attribute settings: {error}");
            }
            state.update_attribute_candidates(network.as_ref(), &resource, &tags);
        }
        if let Some(remote) = self.remote.as_mut() {
            remote.mod_menu = menu;
        }
    }

    pub(super) fn sync_machine_menu_context(&mut self) {
        let provider = self
            .remote
            .as_ref()
            .and_then(|remote| remote.menu_target)
            .map(|pos| {
                self.res
                    .facts()
                    .get(self.world.block(pos[0], pos[1], pos[2]))
                    .name
                    .clone()
            });
        if let (Some(provider), Some(Menu::Standard(state))) = (provider, self.mod_menu_mut()) {
            state.set_titanium_provider(&provider);
        }
        let tag = self.remote.as_ref().and_then(|remote| {
            let pos = remote.menu_target?;
            let (state, tag) = remote.menu_tiles.get(&pos)?;
            (self.world.loaded(pos[0], pos[2])
                && *state == self.world.block(pos[0], pos[1], pos[2]))
            .then(|| tag.clone())
        });
        if let Some(tag) = tag {
            match self.mod_menu_mut() {
                Some(Menu::MagicTech(state)) => state.set_machine_tag(&tag),
                Some(Menu::Standard(state)) => state.set_titanium_tag(&tag),
                Some(Menu::Create(state)) => state.sync_block_entity(&tag),
                Some(Menu::StorageMenu(state)) => {
                    if let Some(link) = tag.get("linkedStorageControllerPosition") {
                        apply_storage_link(state, link);
                    }
                }
                _ => {}
            }
        }
    }

    fn sync_equipment_context(&mut self) {
        if !matches!(self.mod_menu(), Some(Menu::Equipment(_))) {
            return;
        }
        let cached = self
            .remote
            .as_ref()
            .and_then(|remote| match remote.equipment_sync.as_ref() {
                Some(Menu::Equipment(state)) => Some(state.clone()),
                _ => None,
            });
        if let (Some(cached), Some(Menu::Equipment(state))) = (cached, self.mod_menu_mut()) {
            state.inherit_sync(&cached);
        }
    }

    pub(super) fn sync_transporter_context(&mut self) {
        let entity = match self.mod_menu() {
            Some(Menu::StorageMenu(state)) => state.transporter_entity(),
            _ => None,
        };
        let context = entity.and_then(|entity| {
            let filter = self.remote.as_ref()?.transporter_filters.get(&entity)?;
            Some((entity, filter.0, filter.1.clone()))
        });
        if let (Some((entity, blacklist, tag)), Some(Menu::StorageMenu(state))) = (context, self.mod_menu_mut()) {
            state.set_transporter_filter(entity, blacklist, tag.as_deref());
        }
    }

    fn refresh_chipped_candidates(&mut self) {
        let Some(Menu::MagicTech(state)) = self.mod_menu() else {
            return;
        };
        let Some(slot) = state.selected_player_slot() else {
            return;
        };
        let source = self
            .inventory
            .get(slot)
            .and_then(Option::as_ref)
            .map(|stack| stack.item.to_string())
            .unwrap_or_default();
        let Some(Menu::MagicTech(state)) = self.mod_menu_mut() else {
            return;
        };
        if !state.candidate_source_changed(&source) {
            return;
        }
        let items = if source.is_empty() {
            Vec::new()
        } else {
            magic_tech_menus::chipped_results(
                &self.options.resources,
                &self.res.items().item_tags,
                &source,
            )
        };
        let rows = items
            .into_iter()
            .enumerate()
            .filter_map(|(index, name)| {
                let item = self
                    .remote
                    .as_ref()?
                    .builtin
                    .get("minecraft:item")?
                    .id(&name)?;
                Some((
                    index as i32,
                    self.pack.names.display_item(&name),
                    Some(horizon_protocol::item::Stack::new(item, 1)),
                ))
            })
            .collect();
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
            state.set_candidates(rows);
        }
    }

    fn sync_waystones_context(&mut self) {
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let globals = remote.waystones.clone();
        let dimension = remote
            .sable_dimension
            .clone()
            .unwrap_or_else(|| "minecraft:overworld".into());
        let position = self
            .player
            .as_ref()
            .map(|player| [player.position.x, player.position.y, player.position.z])
            .unwrap_or([0.0; 3]);
        if let Some(Menu::Waystones(state)) = self.mod_menu_mut() {
            state.set_globals(&globals);
            state.set_player_context(&dimension, position);
        }
    }

    fn menu_stack_767(&self, stack: Option<&ItemStack>) -> Option<Vec<u8>> {
        horizon_client::item_sync::optional_stack_767(stack, |name| {
            self.remote
                .as_ref()?
                .builtin
                .get("minecraft:item")?
                .id(name)
        })
    }

    pub(super) fn sync_mod_menu_items(&mut self) {
        let globals = self.remote.as_ref().map(|remote| remote.menu_registries.clone());
        if let (Some(globals), Some(Menu::MagicTech(state))) = (globals, self.mod_menu_mut()) {
            state.set_registry_globals(&globals);
        }
        let titanium_host=match self.mod_menu() { Some(Menu::Standard(state))=>state.titanium_host_slot(self.selected),_=>None };
        if let Some(host)=titanium_host {
            let provider=match host { 504=>self.offhand.as_ref(),500..=503=>self.armor.get(host-500).and_then(Option::as_ref),_=>self.inventory.get(host).and_then(Option::as_ref) }
                .map(|stack|stack.item.to_string()).unwrap_or_default();
            if let Some(Menu::Standard(state))=self.mod_menu_mut() { state.set_titanium_provider(&provider); }
        }
        if self.remote_menu_type() == Some("supplementaries:notice_board") {
            let pages = self.mod_menu_slots().first().and_then(Option::as_ref)
                .and_then(|stack| stack.data()).map(|data| {
                    data.written.as_ref().map(|book| book.pages.clone()).unwrap_or_else(|| data.writable_pages.clone())
                }).unwrap_or_default();
            if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() { state.set_notice_pages(pages); }
        }
        if self.remote_menu_type() == Some("apotheosis:augmenting") {
            let context = self.mod_menu_slots().first().and_then(Option::as_ref).map(|stack| {
                let category = self.remote.as_ref().and_then(|remote| remote.menu_registries.item_category(&stack.item)).map(str::to_owned);
                let rarity = Self::menu_component_value(stack, "apotheosis:rarity").and_then(|bytes| {
                    let mut reader = Reader::new(&bytes);
                    let value = reader.string(32767).ok()?.to_owned();
                    (reader.remaining() == 0).then_some(value)
                });
                (category, rarity)
            }).unwrap_or_default();
            let affixes = self.mod_menu_slots().first().and_then(Option::as_ref)
                .and_then(|stack| Self::menu_component_value(stack,"apotheosis:affixes"));
            if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
                state.set_augment_context(context.0.as_deref(), context.1.as_deref());
                if state.set_affixes_component(affixes.as_deref().unwrap_or(&[0])).is_err() { state.set_candidates(Vec::new()); }
            }
        }
        if self.remote_menu_type() == Some("apothic_enchanting:library") {
            let context = self.mod_menu().and_then(Menu::context_target).and_then(|pos| {
                let remote = self.remote.as_ref()?;
                let (block,tag)=remote.menu_tiles.get(&pos)?;
                if !self.world.loaded(pos[0],pos[2]) || *block != self.world.block(pos[0],pos[1],pos[2]) { return None; }
                let registry = remote.registries.registries.get("minecraft:enchantment")?;
                Some((tag.clone(),registry.iter().enumerate().map(|(id,(name,_))|(id as i32,name.clone())).collect::<Vec<_>>()))
            });
            if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
                if let Some((tag,registry))=context { state.set_library_tag(&tag,&registry); } else { state.set_candidates(Vec::new()); }
            }
        }
        if self.remote_menu_type() == Some("apotheosis:gem_case") {
            let tag=self.mod_menu().and_then(Menu::context_target).and_then(|pos| self.remote.as_ref()?.menu_tiles.get(&pos).filter(|(block,_)|self.world.loaded(pos[0],pos[2]) && *block==self.world.block(pos[0],pos[1],pos[2])).map(|(_,tag)|tag.clone()));
            if let Some(Menu::MagicTech(state))=self.mod_menu_mut() {
                if let Some(tag)=tag { state.set_gem_tag(&tag); } else { state.set_gem_catalogue(Vec::new()); }
            }
        }
        self.sync_backpack_layout();
        self.sync_pipez_context();
        let upgrade_items = match self.mod_menu() {
            Some(Menu::Equipment(state)) => Some(
                state
                    .upgrade_slot_range()
                    .map(|slot| {
                        self.mod_menu_slots()
                            .get(slot)
                            .and_then(Option::as_ref)
                            .map(horizon_items::item_nbt::item_to_nbt)
                    })
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        };
        if let (Some(items), Some(Menu::Equipment(state))) = (upgrade_items, self.mod_menu_mut()) {
            if let Err(error) = state.sync_upgrade_items(items) {
                log::debug!("Backpack upgrade metadata: {error}");
            }
        }
        self.sync_toms_sort_context();
        self.sync_server_sync_context();
        self.sync_create_context();
        self.sync_machine_menu_context();
        self.resolve_create_categories();
        if self.remote_menu_type() == Some("occultism:storage_remote") {
            let host = match self.mod_menu() {
                Some(Menu::StorageMenu(state)) => state.controller_host_slot(),
                _ => None,
            };
            let stack = match host {
                Some(504) => self.offhand.as_ref(),
                Some(slot) => self.inventory.get(slot).and_then(Option::as_ref),
                None => None,
            };
            let link = stack
                .and_then(|stack| stack.data()?.other("occultism:linked_storage_controller"))
                .cloned();
            if let Some(Menu::StorageMenu(state)) = self.mod_menu_mut() {
                state.clear_linked_controller();
                if let Some(link) = link {
                    apply_storage_link(state, &link);
                }
            }
        }
        self.sync_equipment_context();
        self.sync_transporter_context();
        self.refresh_chipped_candidates();
        let document = self
            .mod_menu_slots()
            .first()
            .and_then(Option::as_ref)
            .and_then(|stack| stack.data()?.other("computercraft:printout"))
            .cloned();
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            let title = match document.as_ref().and_then(|tag| tag.get("title")) {
                Some(Tag::String(value)) => value.to_string_lossy(),
                _ => String::new(),
            };
            let lines = match document.as_ref().and_then(|tag| tag.get("lines")) {
                Some(Tag::List(lines)) => lines.as_slice(),
                _ => &[],
            };
            let lines = lines
                .iter()
                .filter_map(|line| match (line.get("text"), line.get("foreground")) {
                    (Some(Tag::String(text)), Some(Tag::String(color))) => {
                        Some((text.to_string_lossy(), color.to_string_lossy()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            state.sync_printout(
                &title,
                lines
                    .iter()
                    .map(|(text, color)| (text.as_str(), color.as_str())),
            );
        }
        let entity = self.remote.as_ref().map(|remote| remote.entity_id);
        if let (Some(entity), Some(Menu::Equipment(state))) = (entity, self.mod_menu_mut()) {
            state.set_player_entity(entity);
        }
        let spell_rows = self
            .mod_menu_slots()
            .first()
            .and_then(Option::as_ref)
            .and_then(|stack| stack.data()?.other("irons_spellbooks:spell_container"))
            .map(|tag| {
                let count = match tag.get("maxSpells") {
                    Some(Tag::Int(n)) => (*n).clamp(0, 15),
                    _ => 0,
                };
                (0..count)
                    .map(|index| {
                        let spell = match tag.get("data") {
                            Some(Tag::List(entries)) => entries
                                .iter()
                                .find(|entry| entry.get("index") == Some(&Tag::Int(index))),
                            _ => None,
                        };
                        let name = match spell.and_then(|entry| entry.get("id")) {
                            Some(Tag::String(id)) => id.to_string_lossy(),
                            _ => "Empty".into(),
                        };
                        (index, name, None)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if self.remote_menu_type() == Some("irons_spellbooks:inscription_table_menu") {
            if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
                state.set_candidates(spell_rows);
            }
        }
    }

    pub(super) fn ae2_toolbox_slot(&self) -> Option<usize> {
        self.inventory
            .iter()
            .chain(self.armor.iter().rev())
            .chain(std::iter::once(&self.offhand))
            .position(|slot| {
                slot.as_ref()
                    .is_some_and(|stack| &*stack.item == "ae2:network_tool")
            })
    }

    fn mod_menu(&self) -> Option<&Menu> {
        self.remote.as_ref()?.mod_menu.as_ref()
    }

    pub(super) fn mod_menu_is_pocket_overlay(&self) -> bool {
        matches!(self.mod_menu(), Some(Menu::ComputerCraft(state)) if state.variant.no_terminal_screen())
    }

    pub(super) fn mod_menu_blocks_controller_slot(&self, slot: usize, input: Input) -> bool {
        matches!(self.mod_menu(), Some(Menu::Create(state))
            if state.blocks_controller_slot(slot, self.selected, input))
    }

    pub(super) fn mod_menu_ghost_edit(
        &self,
        slot: usize,
        input: Input,
    ) -> Option<Option<ItemStack>> {
        let Some(Menu::Create(state)) = self.mod_menu() else {
            return None;
        };
        state.ghost_edit(slot, input, self.carried.as_ref())
    }

    fn mod_menu_mut(&mut self) -> Option<&mut Menu> {
        self.remote.as_mut()?.mod_menu.as_mut()
    }

    fn mod_menu_slots(&self) -> &[Option<ItemStack>] {
        self.container_kind()
            .map(|kind| kind.slots())
            .unwrap_or_default()
    }

    pub(super) fn mod_menu_size(&self) -> Option<(f32, f32)> {
        self.mod_menu().map(Menu::size)
    }

    pub(super) fn mod_menu_slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        self.mod_menu()?.slot_position(slot)
    }

    pub(super) fn mod_menu_filter_slots(&self, slots: &mut Vec<usize>) {
        if let Some(menu) = self.mod_menu() {
            menu.filter_slots(slots, self.mod_menu_slots());
        }
    }

    pub(super) fn mod_menu_hides_inventory(&self) -> bool {
        self.mod_menu().is_some_and(Menu::hides_inventory)
    }

    pub(super) fn mod_menu_contains_extension(&self, point: (f32, f32)) -> bool {
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu()
            && state.contains_extension(point)
        {
            return true;
        }
        if self
            .mod_menu()
            .and_then(Menu::terminal)
            .is_some_and(|state| state.contains_extension(point))
        {
            return true;
        }
        if matches!(self.mod_menu(), Some(Menu::CbcFuze(_))) {
            return cbc_fuzes::State::preview_at(point);
        }
        let Some(Menu::Ae2Machine(state)) = self.mod_menu() else {
            return false;
        };
        if let Some(data) = state.processing() {
            data.contains_extension(point, self.mod_menu_slots())
        } else {
            state.contains_extension(point)
        }
    }

    pub(super) fn mod_menu_resize(&mut self, height: f32) {
        if let Some(Menu::Storage(state)) = self.mod_menu_mut() {
            state.resize(height);
        }
    }

    pub(super) fn mod_menu_status(&self) -> Value {
        let (Some(menu), Some(id)) = (self.mod_menu(), self.remote_menu_type()) else {
            return Value::Null;
        };
        let mut status = json!({ "id": id, "window": self.remote_menu_id() });
        match menu {
            Menu::Storage(_) => {}
            Menu::Ae2Machine(state) => status["ae2_machine"] = state.status(),
            Menu::Cooking(state, target) => {
                status["cook_times"] = json!(state.cook_times());
                status["heated"] = json!(self.cooking_pot_heated(*target));
            }
            Menu::Reforging(state) => status["reforging_costs"] = json!(state.base_costs()),
            Menu::CbcFuze(state) => status["cbc_fuze"] = state.status(),
            Menu::Waystones(state) => status["waystones"] = state.status(),
            Menu::Standard(state) => status["standard"] = state.status(),
            Menu::Create(state) => status["create"] = state.status(),
            Menu::ComputerCraft(state) => status["computercraft"] = state.status(),
            Menu::StorageMenu(state) => status["storage_menu"] = state.status(),
            Menu::Equipment(state) => status["equipment"] = state.status(),
            Menu::MagicTech(state) => status["magic_tech"] = state.status(),
            Menu::Ae2Extra(state) => status["ae2_extra"] = json!(state.variant.id()),
            Menu::ArcaneAnvil | Menu::Supplementaries(_) => {}
        }
        if let Some(state) = menu.terminal() {
            let entries: Vec<_> = state
                .visible_entries()
                .map(|(_, e)| {
                    json!({
                        "resource": e.key.resource,
                        "stored": e.stored,
                        "craftable": e.craftable
                    })
                })
                .collect();
            status["storage_visible"] = json!(entries);
            status["storage_diagnostics"] = json!(state.diagnostics());
        }
        status
    }

    pub(super) fn mod_menu_nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut nodes = Vec::new();
        match self.mod_menu() {
            Some(Menu::CbcFuze(state)) => return state.nodes((ox, oy)),
            Some(Menu::Waystones(state)) => return state.nodes((ox, oy)),
            Some(Menu::Ae2Extra(state)) => nodes = state.nodes((ox, oy)),
            Some(Menu::Standard(state)) => return state.nodes((ox, oy)),
            Some(Menu::Create(state)) => return state.nodes((ox, oy)),
            Some(Menu::ComputerCraft(state)) => return state.nodes((ox, oy)),
            Some(Menu::StorageMenu(state)) => return state.nodes((ox, oy)),
            Some(Menu::Equipment(state)) => return state.nodes((ox, oy)),
            Some(Menu::MagicTech(state)) => return state.nodes((ox, oy)),
            _ => {}
        }
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu() {
            if let Some(data) = state.processing() {
                return data.nodes((ox, oy), self.mod_menu_slots(), |key, fallback| {
                    self.translate(key, fallback)
                });
            }
            return state.nodes((ox, oy), self.has_shift_down() || self.has_control_down());
        }
        let Some(state) = self.mod_menu().and_then(Menu::terminal) else {
            return nodes;
        };
        let [x, y, w, h] = ae2::SEARCH;
        let search = Node {
            id: "ae2-search".into(),
            kind: Kind::Button,
            label: Some(self.translate("horizon.menu.ae2.search", "Search ME storage")),
            rect: [ox + x, oy + y, w, h],
            enabled: true,
        };
        nodes.extend(
            std::iter::once(search).chain(state.visible_entries().enumerate().map(
                |(index, ((x, y), entry))| Node {
                    id: format!("ae2-entry-{index}"),
                    kind: Kind::Button,
                    label: Some(entry.key.name.clone()),
                    rect: [ox + x, oy + y, 16.0, 16.0],
                    enabled: true,
                },
            )),
        );
        nodes
    }

    fn cooking_pot_heated(&self, target: Option<[i32; 3]>) -> bool {
        let Some([x, y, z]) = target else {
            return false;
        };
        let state_at = |dy| {
            self.pack
                .assets
                .registry
                .state(self.world.block(x, y + dy, z))
        };
        let is_heat = |name: &str| {
            self.block_in_tag("farmersdelight:heat_sources", name)
                || matches!(
                    name,
                    "minecraft:magma_block"
                        | "minecraft:lava_cauldron"
                        | "farmersdelight:stove"
                        | "minecraft:lava"
                )
                || self.block_in_tag("minecraft:campfires", name)
                || self.block_in_tag("minecraft:fire", name)
        };
        let Some(below) = state_at(-1) else {
            return false;
        };
        let source = if is_heat(&below.name) {
            Some(below)
        } else if self.block_in_tag("farmersdelight:heat_conductors", &below.name)
            || matches!(below.name.as_str(), "minecraft:hopper" | "create:chute")
        {
            state_at(-2).filter(|block| is_heat(&block.name))
        } else {
            None
        };
        source.is_some_and(|block| {
            block
                .properties
                .get("lit")
                .is_none_or(|value| value == "true")
        })
    }

    pub(super) fn draw_mod_menu(&mut self, batch: &mut HudBatch) -> bool {
        let Some(menu) = self.mod_menu() else {
            return false;
        };
        let origin @ (ox, oy) = self.inventory_origin(batch);
        let atlas = &self.gui.atlas;
        let title = self
            .remote_menu_title()
            .map_or_else(String::new, |text| text.plain());
        let inventory = self.translate("container.inventory", "Inventory");
        let background_drawn = matches!(
            menu,
            Menu::Ae2Extra(_) | Menu::Standard(_) | Menu::Create(_)
                | Menu::ComputerCraft(_) | Menu::MagicTech(_)
        ) && self.remote_menu_type().is_some_and(|id| {
            let side = match menu {
                Menu::MagicTech(state) => state
                    .side_panel()
                    .map_or(screen_background::SidePanel::Hidden, screen_background::SidePanel::Rect),
                _ => screen_background::SidePanel::Remainder,
            };
            screen_background::draw(batch, atlas, origin, menu.size(), id, side, || {
                self.slots()
                    .into_iter()
                    .filter_map(|slot| menu.slot_position(slot))
            })
        });
        let inventory_color = match menu {
            Menu::MagicTech(state) => state.variant.inventory_label_color(),
            _ => Some(0xff404040),
        };
        if background_drawn
            && let Some(color) = inventory_color
            && let Some((x, y)) = menu.slot_position(9)
        {
            batch.text(atlas, &inventory, ox + x, oy + y - 11.0, color, false);
        }
        match menu {
            Menu::Storage(state) => {
                state.draw(batch, atlas, origin, &title);
            }
            Menu::Ae2Machine(state) => {
                state.draw(
                    batch,
                    atlas,
                    origin,
                    &title,
                    &inventory,
                    self.has_shift_down() || self.has_control_down(),
                    |key, fallback| self.translate(key, fallback),
                );
                if let Some(entity) = self.container_kind() {
                    state.draw_machine_contents(batch, atlas, origin, entity.slots());
                }
                if let Some(data) = state.processing() {
                    for &(item, x, y) in data.pictograms() {
                        self.draw_item(batch, &ItemStack::new(item, 1), ox + x, oy + y);
                    }
                }
            }
            Menu::Cooking(state, target) => {
                state.draw(
                    batch,
                    atlas,
                    origin,
                    &title,
                    &inventory,
                    self.cooking_pot_heated(*target),
                );
            }
            Menu::Reforging(state) => {
                let slots = self
                    .container_kind()
                    .map(|entity| entity.slots())
                    .unwrap_or_default();
                let count = |slot: usize| {
                    slots
                        .get(slot)
                        .and_then(Option::as_ref)
                        .map_or(0, |stack| stack.count as i32)
                };
                state.draw(
                    batch,
                    atlas,
                    origin,
                    &title,
                    &inventory,
                    apotheosis::View {
                        sigils: count(2),
                        materials: count(1),
                        levels: self.experience.level as i32,
                        creative: self.creative,
                        has_results: (3..6).any(|slot| count(slot) > 0),
                    },
                );
            }
            Menu::ArcaneAnvil => arcane_anvil::draw(batch, atlas, origin, &title, &inventory),
            Menu::CbcFuze(state) => {
                state.draw(batch, atlas, origin, &title);
                if let Some(stack) = self.to_stack(state.preview()) {
                    let [left, top, width, height] = cbc_fuzes::PREVIEW;
                    let (x, y) = (ox + left, oy + top);
                    let start = batch.vertices.len();
                    self.draw_item_model(batch, &stack, x, y);
                    batch.scale_since(start, x, y, width / 16.0, height / 16.0);
                }
            }
            Menu::Supplementaries(state) => state.draw(batch, atlas, origin, &title, &inventory),
            Menu::Waystones(state) => {
                state.draw(
                    batch,
                    atlas,
                    origin,
                    &title,
                    self.cursor,
                    |key, fallback| self.translate(key, fallback),
                );
            }
            Menu::Ae2Extra(state) => {
                state.draw(batch, atlas, origin, &title, self.cursor, background_drawn);
                for ((x, y), stack) in state.visible_items() {
                    if let Some(item) = self.to_stack(&Some(stack.clone())) {
                        self.draw_item(batch, &item, ox + x, oy + y);
                    }
                }
            }
            Menu::Standard(state) => {
                state.draw(
                    batch,
                    atlas,
                    origin,
                    &title,
                    self.cursor,
                    |key, fallback| self.translate(key, fallback),
                    background_drawn,
                );
                if state.id() == "cataclysm:weapon_fusion" {
                    let slots = self.mod_menu_slots();
                    let occupied =
                        std::array::from_fn(|i| slots.get(i).is_some_and(Option::is_some));
                    state.draw_weapon_fusion_error(batch, atlas, origin, occupied);
                }
            }
            Menu::Create(state) => {
                state.draw(batch, atlas, origin, &title, self.cursor, background_drawn);
                for ((x, y), stack) in state.visible_items() {
                    if let Some(item) = self.to_stack(&Some(stack.clone())) {
                        self.draw_item(batch, &item, ox + x, oy + y);
                    }
                }
                self.draw_create_ghosts(batch, state, (ox, oy));
            }
            Menu::ComputerCraft(state) => {
                state.draw(batch, atlas, origin, &title, self.cursor, background_drawn);
            }
            Menu::StorageMenu(state) => {
                state.draw(batch, atlas, origin, &title, self.cursor);
                for ((x, y), item, count) in state.visible_entries() {
                    if let Some(stack) = self.to_stack(&Some(item.clone())) {
                        self.draw_item_model(batch, &stack, ox + x, oy + y);
                        self.draw_item_decorations(
                            batch,
                            &stack,
                            ox + x,
                            oy + y,
                            Some(ae2::format_count(count, false)),
                        );
                    }
                }
            }
            Menu::Equipment(state) => state.draw(batch, atlas, origin, &title, self.cursor),
            Menu::MagicTech(state) => {
                state.draw(batch, atlas, origin, &title, self.cursor, background_drawn);
                for (stack, x, y) in state.visible_trade_items() {
                    if let Some(item) = self.to_stack(&Some(stack.clone())) {
                        self.draw_item(batch, &item, ox + x, oy + y);
                    }
                }
            }
        }
        if let Some(state) = menu.terminal() {
            for ((x, y), entry) in state.visible_entries() {
                if let Some(stack) = self.to_stack(&entry.key.item) {
                    self.draw_item(batch, &stack, ox + x, oy + y);
                }
            }
        }
        if matches!(self.mod_menu(), Some(Menu::Cooking(..))) && self.slot_view(307).is_none() {
            farmers_delight::draw_empty_container_slot(batch, &self.gui.atlas, origin);
        }
        true
    }

    pub(super) fn draw_mod_menu_overlay(&self, batch: &mut HudBatch, origin: (f32, f32)) {
        if let Some(state) = self.mod_menu().and_then(Menu::terminal) {
            state.draw_overlay(
                batch,
                &self.gui.atlas,
                origin,
                (self.cursor.0 - origin.0, self.cursor.1 - origin.1),
            );
        }
        match self.mod_menu() {
            Some(Menu::Ae2Machine(state)) if self.carried.is_none() => {
                let point = (self.cursor.0 - origin.0, self.cursor.1 - origin.1);
                let slots = self.mod_menu_slots();
                if let Some(data) = state.processing()
                    && let Some(line) =
                        data.tooltip(point, slots, |key, fallback| self.translate(key, fallback))
                {
                    let lines = [(Text::literal(line), u32::MAX)];
                    self.draw_tooltip_lines(batch, &lines, self.cursor.0, self.cursor.1);
                } else if let Some(data) = state.vibration_chamber()
                    && let Some(lines) = data.generation_tooltip(point, slots)
                {
                    let lines = lines.map(|line| (Text::literal(line), u32::MAX));
                    self.draw_tooltip_lines(batch, &lines, self.cursor.0, self.cursor.1);
                }
            }
            _ => {}
        }
    }

    pub(super) fn mod_menu_payload(&mut self, channel: &str, bytes: &[u8]) {
        if let Some(remote) = self.remote.as_mut() {
            match remote.server_sync.payload(channel, bytes) {
                Ok(server_sync::Handled::Swapped) => {
                    self.sync_mod_menu_items();
                    return;
                }
                Ok(server_sync::Handled::Consumed) => return,
                Err(error) => {
                    log::debug!("horizon_sync payload {channel}: {error}");
                    return;
                }
                Ok(server_sync::Handled::Ignored) => {}
            }
        }
        if let Some(remote) = self.remote.as_mut() {
            match remote.menu_registries.payload(channel, bytes) {
                Ok(true) => {
                    self.sync_mod_menu_items();
                    return;
                }
                Err(error) => {
                    log::debug!("Menu registry payload {channel}: {error}");
                    return;
                }
                Ok(false) => {}
            }
        }
        if channel == "accessories:main" {
            let window = self.remote_menu_id();
            if let Some(remote) = self.remote.as_mut() {
                if remote.equipment_sync.is_none() {
                    remote.equipment_sync =
                        equipment_menus::State::open("accessories:original_menu", &[])
                            .and_then(Result::ok)
                            .map(Menu::Equipment);
                }
                if let Some(Menu::Equipment(state)) = remote.equipment_sync.as_mut() {
                    state.set_player_entity(remote.entity_id);
                    if let Err(error) = state.payload(channel, bytes, window) {
                        log::debug!("Accessories session payload: {error}");
                    }
                }
            }
            self.sync_equipment_context();
            return;
        }
        if let Some(remote) = self.remote.as_mut() {
            match remote.waystones.payload(channel, bytes) {
                Ok(true) => {
                    self.sync_waystones_context();
                    if !matches!(
                        channel,
                        "waystones:update_waystone" | "waystones:waystone_removed"
                    ) {
                        return;
                    }
                }
                Err(error) => {
                    log::debug!("Waystones session payload {channel}: {error}");
                    return;
                }
                Ok(false) => {}
            }
        }
        let id = self.remote_menu_id();
        let mut contents_update = None;
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu_mut() {
            if let Err(err) = state.apply_payload(id, channel, bytes) {
                log::debug!("AE2 machine payload {channel}: {err}");
            }
            return;
        }
        let mut menu = self
            .remote
            .as_mut()
            .and_then(|remote| remote.mod_menu.take());
        match &mut menu {
            Some(Menu::Standard(state)) => {
                if let Err(error) = state.payload(channel, bytes) {
                    log::debug!("Standard menu payload {channel}: {error}");
                }
            }
            Some(Menu::Storage(state)) => {
                let result = state.apply_payload(id, channel, bytes, |kind, reader| {
                    self.decode_storage_key(kind, reader)
                });
                if let Err(err) = result
                    && state.record_decode_error()
                {
                    log::warn!("AE2 terminal payload {channel}: {err}");
                }
            }
            Some(Menu::Ae2Extra(state)) => {
                if let Err(err) = state.payload(id, channel, bytes, |kind, reader| {
                    self.decode_storage_key(kind, reader)
                }) {
                    log::debug!("AE2 extra payload {channel}: {err}");
                }
            }
            Some(Menu::Waystones(state)) => {
                if let Err(err) = state.payload(channel, bytes) {
                    log::debug!("Waystones payload {channel}: {err}");
                }
            }
            Some(Menu::Create(state)) => {
                if let Err(err) = state.payload(channel, bytes) {
                    log::debug!("Create menu payload {channel}: {err}");
                } else {
                    state.set_item_names(|stack| {
                        self.to_stack(&Some(stack.clone()))
                            .map(|item| self.pack.names.display_item(&item.item))
                            .unwrap_or_else(|| format!("item {}", stack.item))
                    });
                }
            }
            Some(Menu::ComputerCraft(state)) => {
                if let Err(err) = state.payload(id, channel, bytes) {
                    log::debug!("ComputerCraft payload {channel}: {err}");
                }
            }
            Some(Menu::StorageMenu(state)) => {
                if let Err(err) = state.payload(channel, bytes, |stack| {
                    self.to_stack(&Some(stack.clone()))
                        .map(|item| self.pack.names.display_item(&item.item))
                        .unwrap_or_else(|| format!("item {}", stack.item))
                }) {
                    log::debug!("Storage menu payload {channel}: {err}");
                } else if let Some(cursor) = state.take_cursor_update() {
                    self.carried = self.to_stack(&cursor);
                }
            }
            Some(Menu::Equipment(state)) => {
                if let Err(err) = state.payload(channel, bytes, id) {
                    log::debug!("Equipment menu payload {channel}: {err}");
                } else {
                    if let Some(cursor) = state.take_cursor_update() {
                        self.carried = self.to_stack(&cursor);
                    }
                    contents_update = state.take_contents_update();
                }
            }
            Some(Menu::MagicTech(state)) => {
                if let Err(err) = state.payload(channel, bytes, id) {
                    log::debug!("Magic/tech menu payload {channel}: {err}");
                }
            }
            _ => {}
        }
        if let Some(remote) = self.remote.as_mut() {
            remote.mod_menu = menu;
        }
        if let Some((state, items, carried)) = contents_update {
            self.apply_mod_menu_contents(id, state, items, carried);
        }
    }

    fn decode_storage_key(&self, kind: i32, reader: &mut Reader<'_>) -> Result<ae2::Key> {
        let remote = self
            .remote
            .as_ref()
            .ok_or_else(|| horizon_protocol::Error::new("closed terminal"))?;
        let name = |registry, id| {
            remote
                .builtin
                .get(registry)
                .and_then(|values| values.name(id))
        };
        let key_type = name("ae2:keytypes", kind).or(match kind {
            0 => Some("ae2:i"),
            1 => Some("ae2:f"),
            _ => None,
        });
        let item;
        let resource;
        let display;
        match key_type {
            Some("ae2:i") => {
                let stack = decode_slot_767(reader)?
                    .ok_or_else(|| horizon_protocol::Error::new("empty item key"))?;
                resource = name("minecraft:item", stack.item)
                    .map_or_else(|| format!("item {}", stack.item), str::to_owned);
                display = self.pack.names.display_item(&resource);
                item = Some(stack);
            }
            Some("ae2:f") => {
                if reader.varint()? <= 0 {
                    return Err(horizon_protocol::Error::new("empty fluid key"));
                }
                let id = reader.varint()?;
                skip_component_patch_767(reader)?;
                resource = name("minecraft:fluid", id)
                    .map_or_else(|| format!("fluid {id}"), str::to_owned);
                display = self.translate(
                    &format!("fluid.{}", resource.replace(':', ".")),
                    resource
                        .split_once(':')
                        .map_or(resource.as_str(), |(_, path)| path),
                );
                item = None;
            }
            _ => {
                return Err(horizon_protocol::Error::new(format!(
                    "unknown AE2 key type {kind}"
                )));
            }
        }
        Ok(ae2::Key {
            name: display,
            resource,
            item,
        })
    }

    pub(super) fn mod_menu_focus(&self) -> bool {
        self.screen == Screen::Inventory
            && match self.mod_menu() {
                Some(Menu::Storage(state)) => state.search_focused(),
                Some(Menu::Ae2Machine(state)) => state.focused(),
                Some(Menu::Ae2Extra(state)) => {
                    state.focused
                        || state
                            .terminal
                            .as_ref()
                            .is_some_and(|terminal| terminal.search_focused())
                }
                Some(Menu::Waystones(state)) => state.focused(),
                Some(Menu::ComputerCraft(state)) => state.focused(),
                Some(Menu::Create(state)) => state.focused(),
                Some(Menu::MagicTech(state)) => state.focused(),
                Some(Menu::Equipment(state)) => state.focused(),
                Some(Menu::Standard(state)) => state.focused(),
                Some(Menu::StorageMenu(state)) => state.focused(),
                _ => false,
            }
    }

    pub(super) fn mod_menu_text(&mut self, text: &str) {
        let id = self.remote_menu_id();
        match self.mod_menu_mut() {
            Some(Menu::Storage(state)) if text.chars().all(|character| !character.is_control()) => {
                state.push_search(text);
            }
            Some(Menu::Ae2Machine(state)) => {
                let action = state.input(text, id);
                self.send_storage_action(action);
            }
            Some(Menu::Ae2Extra(state)) => {
                if state.focused {
                    state.push_text(text);
                } else if text.chars().all(|character| !character.is_control()) {
                    if let Some(terminal) = state.terminal.as_mut() {
                        terminal.push_search(text);
                    }
                }
            }
            Some(Menu::Waystones(state)) => state.push_search(text),
            Some(Menu::ComputerCraft(state)) => {
                let action = state.push_text(text, id);
                self.handle_cc_action(action);
            }
            Some(Menu::Create(state)) => state.push_text(text),
            Some(Menu::MagicTech(state)) => {
                let action = state.push_text(text);
                self.handle_magic_tech_action(action);
            }
            Some(Menu::Equipment(state)) => {
                let action = state.push_text(text);
                self.handle_equipment_action(action);
            }
            Some(Menu::Standard(state)) => {
                let action = state.push_text(text);
                self.handle_magic_tech_action(action);
            }
            Some(Menu::StorageMenu(state)) => {
                let action = state.push_text(text);
                self.handle_storage_menu_action(action);
            }
            _ => {}
        }
    }

    pub(super) fn mod_menu_key(&mut self, key: KeyCode) -> bool {
        if !self.mod_menu_focus() {
            return false;
        }
        if let Some(Menu::Waystones(state)) = self.mod_menu_mut() {
            let handled = state.key(key);
            if state.take_close_request() {
                self.close_container();
                self.screen = Screen::Playing;
                self.capture(true);
            }
            return handled;
        }
        let id = self.remote_menu_id();
        if key == KeyCode::KeyV
            && self.has_control_down()
            && matches!(self.mod_menu(), Some(Menu::ComputerCraft(_)))
        {
            use horizon_client::clipboard::Clipboard;
            let text = self.clipboard.get();
            if let Some(Menu::ComputerCraft(state)) = self.mod_menu() {
                return self.handle_cc_action(state.paste(&text, id));
            }
        }
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu_mut() {
            let action = state.key(key, id);
            if self.send_storage_action(action) {
                return true;
            }
        }
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            let action = state.key(key, id);
            return self.handle_cc_action(action);
        }
        if let Some(Menu::StorageMenu(state)) = self.mod_menu_mut() {
            let (handled, action) = state.key(key);
            self.handle_storage_menu_action(action);
            return handled;
        }
        if let Some(Menu::Create(state)) = self.mod_menu_mut() {
            let action = state.key(key);
            return self.send_storage_action(action);
        }
        if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
            let (handled, action) = state.key(key);
            self.handle_equipment_action(action);
            return handled;
        }
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
            if key == KeyCode::Backspace {
                let action = state.backspace();
                self.handle_magic_tech_action(action);
            }
            return true;
        }
        if let Some(Menu::Standard(state)) = self.mod_menu_mut() {
            if key == KeyCode::Backspace {
                let action = state.backspace();
                self.handle_magic_tech_action(action);
            }
            return true;
        }
        let control = self.has_control_down();
        let id = self.remote_menu_id();
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu_mut() {
            let action = state.key(key, control, id);
            return self.send_storage_action(action);
        }
        let Some(state) = self.mod_menu_mut().and_then(Menu::terminal_mut) else {
            return false;
        };
        match key {
            KeyCode::Backspace => state.backspace_search(),
            KeyCode::Delete if control => state.clear_search(),
            KeyCode::Escape => {
                state.blur_search();
                return false;
            }
            _ => {}
        }
        true
    }

    pub(super) fn mod_menu_key_release(&mut self, key: KeyCode) -> bool {
        if self.screen != Screen::Inventory {
            return false;
        }
        let id = self.remote_menu_id();
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            let action = state.key_release(key, id);
            return self.handle_cc_action(action);
        }
        false
    }

    fn mod_menu_mouse(&self) -> Option<(f32, f32)> {
        self.mod_menu()?;
        let render = self.renderer.as_ref()?;
        let batch = HudBatch::new([render.config.width, render.config.height]);
        let (x, y) = self.inventory_origin(&batch);
        Some((self.cursor.0 - x, self.cursor.1 - y))
    }

    fn send_storage_action(&self, action: ae2::Click) -> bool {
        match action {
            ae2::Click::Ignored => false,
            ae2::Click::Consumed => true,
            ae2::Click::Send(channel, data) => {
                self.send(play::Serverbound::CustomPayload(CustomPayload {
                    channel: channel.into(),
                    data,
                }));
                true
            }
        }
    }

    fn send_container_button(&self, button: i32) -> bool {
        let container = self.remote_menu_id();
        self.send(play::Serverbound::ContainerButtonClick(
            play::ContainerButtonClick { container, button },
        ));
        true
    }

    fn handle_cc_action(&self, action: computercraft::Action) -> bool {
        match action {
            computercraft::Action::Ignored => false,
            computercraft::Action::Consumed => true,
            computercraft::Action::Send(channel, data) => {
                self.send_storage_action(ae2::Click::Send(channel, data))
            }
            computercraft::Action::Button(button) => self.send_container_button(button),
        }
    }

    pub(super) fn mod_menu_dropped_file(&mut self, path: &std::path::Path) {
        if self.screen != Screen::Inventory {
            return;
        }
        let limit = match self.mod_menu() {
            Some(Menu::ComputerCraft(state)) if !state.variant.no_terminal_screen() => {
                state.upload_max_size.clamp(0, 16 * 1024 * 1024) as u64
            }
            _ => return,
        };
        if limit == 0 {
            return;
        }
        let read = || -> std::io::Result<(String, Vec<u8>)> {
            use std::io::Read;
            let name = path.file_name().and_then(|name| name.to_str()).filter(|name| !name.is_empty() && name.encode_utf16().count() <= 128)
                .ok_or_else(|| std::io::Error::other("invalid upload filename"))?.to_owned();
            let file = std::fs::File::open(path)?;
            let metadata = file.metadata()?;
            if !metadata.is_file() || metadata.len() > limit {
                return Err(std::io::Error::other("file exceeds upload limit"));
            }
            let mut bytes = Vec::new();
            file.take(limit + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > limit {
                return Err(std::io::Error::other("file exceeds upload limit"));
            }
            Ok((name, bytes))
        };
        let result = read();
        let id = self.remote_menu_id();
        let upload = self.world.random.next_long() as u64 as u128
            | ((self.world.random.next_long() as u64 as u128) << 64);
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            match result {
                Ok(file) => match state.upload_files(id, upload, &[file]) {
                    Ok(actions) => {
                        for action in actions { self.handle_cc_action(action); }
                    }
                    Err(error) => state.last_upload_msg = Some(error.to_string()),
                },
                Err(error) => state.last_upload_msg = Some(error.to_string()),
            }
        }
    }

    fn handle_storage_menu_action(&self, action: storage_menus::Action) -> bool {
        match action {
            storage_menus::Action::Ignored => false,
            storage_menus::Action::Consumed => true,
            storage_menus::Action::Send(channel, data) => {
                self.send_storage_action(ae2::Click::Send(channel, data))
            }
            storage_menus::Action::SendPair(packets) => {
                for (channel, data) in packets {
                    self.send_storage_action(ae2::Click::Send(channel, data));
                }
                true
            }
            storage_menus::Action::Button(button) => self.send_container_button(button),
        }
    }

    pub(super) fn open_mod_menu(&mut self) {
        self.sync_mod_menu_items();
        self.sync_waystones_context();
        if let Some(Menu::StorageMenu(state)) = self.mod_menu() {
            self.handle_storage_menu_action(state.open_action());
        }
    }

    fn handle_equipment_action(&self, action: equipment_menus::Action) -> bool {
        match action {
            equipment_menus::Action::SendMany(payloads) => {
                for (channel, data) in payloads {
                    self.send_storage_action(ae2::Click::Send(channel, data));
                }
                true
            }
            equipment_menus::Action::Ignored => false,
            equipment_menus::Action::Consumed => true,
            equipment_menus::Action::Send(channel, data) => {
                self.send_storage_action(ae2::Click::Send(channel, data))
            }
            equipment_menus::Action::Button(button) => self.send_container_button(button),
        }
    }

    fn handle_magic_tech_action(&self, action: magic_tech_menus::Action) -> bool {
        match action {
            magic_tech_menus::Action::Ignored => false,
            magic_tech_menus::Action::Consumed => true,
            magic_tech_menus::Action::Send(channel, data) => {
                self.send_storage_action(ae2::Click::Send(channel, data))
            }
            magic_tech_menus::Action::Button(button) => self.send_container_button(button),
            magic_tech_menus::Action::SendStack(channel, mut prefix, stack, suffix) => {
                let item = self.to_stack(&stack);
                let Some(bytes) = self.menu_stack_767(item.as_ref()) else {
                    return true;
                };
                prefix.extend(bytes);
                prefix.extend(suffix);
                self.send_storage_action(ae2::Click::Send(channel, prefix))
            }
        }
    }

    pub(super) fn mod_menu_move_region(&self, slot: usize) -> bool {
        if self.physical_keys.contains(&KeyCode::Space)
            && let Some(menu @ Menu::Ae2Machine(state)) = self.mod_menu()
            && state.processing().is_some()
            && let Some(id) = self.remote_menu_type()
        {
            return self.send_storage_action(menu.processing_move_region(id, slot));
        }
        false
    }

    pub(super) fn mod_menu_quick_move(&self, slot: usize) -> bool {
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu()
            && state.variant == ae2_extra::Variant::PatternAccessTerm
            && slot < 36
            && let Some(wire) = state.outgoing_slot(slot)
        {
            return self.send_storage_action(
                state.quick_move_player_pattern(self.remote_menu_id(), wire as i32),
            );
        }
        false
    }

    pub(super) fn mod_menu_press(&mut self, button: u8) -> bool {
        let Some(pos) = self.mod_menu_mouse() else {
            return false;
        };
        if let Some(Menu::CbcFuze(state)) = self.mod_menu_mut() {
            if button == 0 && cbc_fuzes::State::confirm_at(pos) {
                self.close_container();
                self.screen = Screen::Playing;
                self.capture(true);
                return true;
            }
            return button == 0 && state.select(pos);
        }
        if let Some(Menu::Waystones(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button);
            let pending = state.take_pending();
            let close = state.take_close_request();
            for (channel, data) in pending {
                self.send_storage_action(ae2::Click::Send(channel, data));
            }
            let handled = self.send_storage_action(action);
            if close {
                self.close_container();
                self.screen = Screen::Playing;
                self.capture(true);
            }
            return handled;
        }
        let id = self.remote_menu_id();
        let (shift, control) = (self.has_shift_down(), self.has_control_down());
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu_mut() {
            let action = state.pattern_click(pos, button, shift, control, id);
            if self.send_storage_action(action) {
                return true;
            }
        }
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button, id);
            if self.send_storage_action(action) {
                return true;
            }
        }
        if let Some(Menu::Standard(state)) = self.mod_menu_mut() {
            let action = state.click_action(pos, button);
            if self.handle_magic_tech_action(action) {
                return true;
            }
        }
        if let Some(Menu::Standard(state)) = self.mod_menu()
            && let Some(btn_id) = state.click_button(pos, button)
        {
            return self.send_container_button(btn_id);
        }
        self.create_ghost_click(pos, button);
        if let Some(Menu::Create(state)) = self.mod_menu_mut() {
            // Create saves ghost menus when their confirm button closes the container.
            if state.confirm_at(pos, button) {
                self.close_container();
                self.screen = Screen::Playing;
                self.capture(true);
                return true;
            }
            let action = state.click(pos, button);
            let cleared = if state.variant.is_ghost_editor()
                && matches!(&action, ae2::Click::Send(create_menus::CLEAR_CONTAINER_CHANNEL, _))
            {
                state.slot_count()
            } else {
                0
            };
            for slot in 0..cleared {
                *self.container_slot_mut(slot) = None;
            }
            let sent = self.send_storage_action(action);
            return self.flush_create_categories(false) || sent;
        }
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button, id);
            return self.handle_cc_action(action);
        }
        let (shift, control, space, carried) = (
            self.has_shift_down(),
            self.has_control_down(),
            self.physical_keys.contains(&KeyCode::Space),
            self.carried.is_some(),
        );
        let dimension = self
            .remote
            .as_ref()
            .and_then(|remote| remote.sable_dimension.clone())
            .unwrap_or_else(|| "minecraft:overworld".into());
        let order_wire =
            self.menu_stack_767(self.mod_menu_slots().get(10).and_then(Option::as_ref));
        if let Some(Menu::StorageMenu(state)) = self.mod_menu_mut() {
            state.set_order_context(&dimension, order_wire);
            let action = state.click(pos, button, shift, control, space, carried);
            return self.handle_storage_menu_action(action);
        }
        if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button, id);
            return self.handle_equipment_action(action);
        }
        let cursor_wire = self.menu_stack_767(self.carried.as_ref());
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut()
            && let Some(bytes) = cursor_wire
        {
            let action = state.phantom_click(pos, button, &bytes);
            if self.handle_magic_tech_action(action) {
                return true;
            }
        }
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button, id);
            self.refresh_chipped_candidates();
            return self.handle_magic_tech_action(action);
        }
        let shift = self.has_shift_down();
        let space = self.physical_keys.contains(&KeyCode::Space);
        let carried = self.carried.is_some();
        let creative = self.creative;
        let alternate = shift || self.has_control_down();
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu()
            && let Some(data) = state.processing()
        {
            return self.send_storage_action(data.click(pos, button, self.mod_menu_slots()));
        }
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu_mut() {
            let action = state.click(pos, button, alternate, id);
            return self.send_storage_action(action);
        }
        let Some(state) = self.mod_menu_mut().and_then(Menu::terminal_mut) else {
            return false;
        };
        let action = state.click(pos, button, shift, space, carried, creative, id);
        self.send_storage_action(action)
    }

    pub(super) fn mod_menu_drag(&mut self) {
        let Some(pos) = self.mod_menu_mouse() else {
            return;
        };
        let id = self.remote_menu_id();
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut() {
            let action = state.mouse_drag(pos, id);
            self.handle_cc_action(action);
            return;
        }
        if let Some(state) = self.mod_menu_mut().and_then(Menu::terminal_mut) {
            state.drag_scrollbar(pos.1);
        }
    }

    pub(super) fn mod_menu_release(&mut self, button: u8) -> bool {
        let id = self.remote_menu_id();
        if let Some(pos) = self.mod_menu_mouse()
            && let Some(Menu::ComputerCraft(state)) = self.mod_menu_mut()
        {
            let action = state.mouse_release(pos, button, id);
            return self.handle_cc_action(action);
        }
        if let Some(state) = self.mod_menu_mut().and_then(Menu::terminal_mut) {
            state.release_scrollbar();
        }
        false
    }

    pub(super) fn mod_menu_scroll(&mut self, delta: f32) -> bool {
        if self.mod_menu_is_pocket_overlay() {
            self.selected = horizon_client::mouse::ScrollWheelHandler::next_selection(
                f64::from(delta),
                self.selected as i32,
                9,
            ) as usize;
            return true;
        }
        let Some(pos) = self.mod_menu_mouse() else {
            return false;
        };
        let id = self.remote_menu_id();
        if let Some(Menu::Ae2Extra(state)) = self.mod_menu_mut()
            && state.wheel(pos, delta)
        {
            return true;
        }
        if let Some(Menu::Standard(state)) = self.mod_menu_mut()
            && state.wheel(delta)
        {
            return true;
        }
        if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
            return state.wheel(pos, delta);
        }
        if let Some(Menu::Create(state)) = self.mod_menu_mut() {
            return state.wheel(pos, delta);
        }
        if let Some(Menu::ComputerCraft(state)) = self.mod_menu() {
            return self.handle_cc_action(state.wheel(pos, delta, id));
        }
        if let Some(Menu::Waystones(state)) = self.mod_menu_mut() {
            return state.wheel(pos, delta);
        }
        if let Some(Menu::StorageMenu(state)) = self.mod_menu_mut() {
            let (handled, action) = state.wheel_action(pos, delta);
            self.handle_storage_menu_action(action);
            return handled;
        }
        let shift = self.has_shift_down();
        if let Some(Menu::CbcFuze(state)) = self.mod_menu_mut() {
            return state.scroll(pos, delta, shift);
        }
        let id = self.remote_menu_id();
        let Some(state) = self.mod_menu_mut().and_then(Menu::terminal_mut) else {
            return false;
        };
        let action = state.wheel(pos, delta.round().clamp(-8.0, 8.0) as i32, shift, id);
        self.send_storage_action(action)
    }

    pub(super) fn tick_mod_menu(&mut self) {
        if let Some(Menu::CbcFuze(state)) = self.mod_menu_mut()
            && state.tick()
        {
            let payload = state.payload();
            self.send(play::Serverbound::CustomPayload(payload));
        }
    }

    pub(super) fn submit_mod_menu(&mut self) {
        if let Some(Menu::Waystones(state)) = self.mod_menu()
            && let Some(action) = state.close_action()
        {
            self.send_storage_action(action);
        }
        if let Some(Menu::MagicTech(state)) = self.mod_menu_mut() {
            let action = state.close_action();
            self.handle_magic_tech_action(action);
        }
        self.flush_create_categories(true);
        if let Some(Menu::Create(state)) = self.mod_menu_mut() {
            let action = state.before_close();
            self.send_storage_action(action);
        }
        if let Some(Menu::CbcFuze(state)) = self.mod_menu() {
            self.send(play::Serverbound::CustomPayload(state.payload()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::{Writer, pack_block_pos};
    use horizon_world::nbt::Tag;

    fn open_ae2_item_menu(id: &str, registry_id: i32, host_slot: i32) -> Menu {
        let mut extra = Writer::new();
        extra.string("appeng.menu.locator.InventoryItemLocator");
        extra.i32(host_slot);
        extra.bool(false); // Opening from the held item in midair.
        extra.bool(false); // Not returning from a submenu.
        let mut packet = Writer::new();
        packet.varint(27);
        packet.varint(registry_id);
        packet.nbt(&Tag::String(id.into()));
        packet.byte_array(&extra.data);
        let (open, extra) = advanced_open(&packet.data).unwrap();
        assert_eq!((open.container, open.menu), (27, registry_id));
        Menu::open(id, None, extra, Some(0)).unwrap()
    }

    #[test]
    fn ae2_network_tool_opens_its_nine_card_slots_and_syncs_facade_mode() {
        let id = "ae2:networktool";
        let mut menu = open_ae2_item_menu(id, 133, 2);
        assert_eq!(menu.size(), (176.0, 168.0));
        assert_eq!(menu.slot_count(), 9);
        assert!(menu.slot_locked(2));
        assert!(!menu.slot_locked(0));
        for (wire, local, point) in [
            (0, 300, (62.0, 19.0)),
            (8, 308, (98.0, 55.0)),
            (9, 0, (8.0, 142.0)),
            (44, 35, (152.0, 120.0)),
        ] {
            assert_eq!(menu.incoming_slot(id, wire), Some(local));
            assert_eq!(menu.outgoing_slot(id, local), Some(wire));
            assert_eq!(menu.slot_position(local), Some(point));
        }
        assert_eq!(menu.incoming_slot(id, 45), None);
        let Menu::Ae2Machine(state) = &mut menu else {
            panic!("expected the Network Tool screen");
        };
        let payload = ae2_processing_payload(27, |fields| {
            fields.i16(1);
            fields.bool(true);
        });
        assert!(!state.apply_payload(28, "ae2:", &payload).unwrap());
        assert_eq!(state.status()["facade_mode"], false);
        assert!(state.apply_payload(27, "ae2:", &payload).unwrap());
        assert!(
            state
                .apply_payload(27, "ae2:", &payload[..payload.len() - 1])
                .is_err()
        );
        assert_eq!(state.status(), json!({"host_slot": 2, "facade_mode": true}));
        assert!(matches!(
            state.click((65.0, 23.0), 0, false, 27),
            ae2::Click::Ignored
        ));
    }

    fn check_quartz_name(action: ae2::Click, name: &str) {
        let ae2::Click::Send("ae2:gui_action", bytes) = action else {
            panic!("expected AE2 Quartz Knife name update");
        };
        let mut packet = Reader::new(&bytes);
        assert_eq!(packet.varint().unwrap(), 27);
        assert_eq!(packet.string(20).unwrap(), "setName");
        assert!(packet.bool().unwrap());
        let value = packet.string(256).unwrap();
        assert_eq!(serde_json::from_str::<String>(&value).unwrap(), name);
        assert_eq!(packet.remaining(), 0);
    }

    #[test]
    fn ae2_quartz_knife_maps_input_and_output_and_sends_json_names() {
        let id = "ae2:quartzknife";
        let mut menu = open_ae2_item_menu(id, 130, 40);
        assert_eq!(menu.size(), (176.0, 186.0));
        assert_eq!(menu.slot_count(), 2);
        assert!(menu.slot_locked(504));
        assert!(!menu.slot_locked(0));
        assert_eq!(menu.incoming_slot(id, 0), Some(300));
        assert_eq!(menu.incoming_slot(id, 1), Some(301));
        assert_eq!(menu.outgoing_slot(id, 301), Some(1));
        assert_eq!(menu.incoming_slot(id, 2), Some(0));
        assert_eq!(menu.incoming_slot(id, 37), Some(35));
        assert_eq!(menu.incoming_slot(id, 38), None);
        assert_eq!(menu.slot_position(300), Some((94.0, 44.0)));
        assert_eq!(menu.slot_position(301), Some((134.0, 44.0)));
        let Menu::Ae2Machine(state) = &mut menu else {
            panic!("expected the Quartz Cutting Knife screen");
        };
        assert!(state.focused());
        check_quartz_name(
            state.input("Quartz \"Mk II\" 🧪", 27),
            "Quartz \"Mk II\" 🧪",
        );
        check_quartz_name(
            state.key(KeyCode::Backspace, false, 27),
            "Quartz \"Mk II\" ",
        );
        assert!(matches!(
            state.key(KeyCode::KeyA, true, 27),
            ae2::Click::Consumed
        ));
        check_quartz_name(state.input(&"🧪".repeat(17), 27), &"🧪".repeat(16));
        assert!(matches!(state.input("Overflow", 27), ae2::Click::Consumed));
        assert!(matches!(
            state.click((97.0, 45.0), 0, false, 27),
            ae2::Click::Ignored
        ));
        assert!(!state.focused());
        assert!(matches!(state.input("Ignored", 27), ae2::Click::Ignored));
        assert!(matches!(
            state.click((23.0, 28.0), 0, false, 27),
            ae2::Click::Consumed
        ));
        assert!(matches!(
            state.key(KeyCode::KeyA, true, 27),
            ae2::Click::Consumed
        ));
        check_quartz_name(state.key(KeyCode::Delete, false, 27), "");
        assert_eq!(state.status()["name"], "");
    }

    #[test]
    fn cbc_fuze_advanced_open_and_slotless_layout() {
        for (wire_id, name, input, normalized) in [
            (79, "set_timed_fuze", 498, 495),
            (80, "set_proximity_fuze", 33, 32),
            (81, "set_delayed_impact_fuze", 101, 100),
            (82, "set_delayed_inertia_fuze", 42, 42),
        ] {
            let id = format!("createbigcannons:{name}");
            let mut extra = Writer::new();
            extra.varint(input);
            extra.varint(1); // Preview ItemStack count.
            extra.varint(1400); // Preview item registry ID.
            extra.varint(0); // Added components.
            extra.varint(0); // Removed components.
            let mut packet = Writer::new();
            packet.varint(12);
            packet.varint(wire_id);
            packet.nbt(&Tag::String(id.as_str().into()));
            packet.byte_array(&extra.data);

            let (open, extra) = advanced_open(&packet.data).unwrap();
            assert_eq!((open.container, open.menu), (12, wire_id));
            let menu = Menu::open(&id, None, extra, None).unwrap();
            assert_eq!(menu.size(), (179.0, 83.0));
            assert_eq!(menu.slot_count(), 0);
            assert_eq!(menu.slot_position(0), None);
            assert_eq!(menu.incoming_slot(&id, 0), None);
            assert_eq!(menu.outgoing_slot(&id, 0), None);
            let Menu::CbcFuze(state) = menu else {
                panic!("expected the CBC fuze screen");
            };
            assert_eq!(state.status()["value"], normalized);
            assert_eq!(state.status()["server_value"], input);
            assert_eq!(state.preview().as_ref().unwrap().item, 1400);
            let payload = state.payload();
            let mut value = Reader::new(&payload.data);
            assert_eq!(value.varint().unwrap(), 7);
            assert_eq!(value.varint().unwrap(), normalized);
            assert_eq!(value.remaining(), 0);
            assert!(Menu::open(&id, None, &extra[..extra.len() - 1], None).is_none());
            assert!(Menu::open(&id, None, &[1, 0], None).is_none());
            let mut trailing = extra.to_vec();
            trailing.push(0);
            assert!(Menu::open(&id, None, &trailing, None).is_none());
        }
    }

    #[test]
    fn cbc_fuze_scroll_debounces_and_confirm_sends_cbc_value() {
        let id = "createbigcannons:set_timed_fuze";
        let Some(Menu::CbcFuze(mut state)) = Menu::open(id, None, &[1, 1, 1, 0, 0], None) else {
            panic!("expected the CBC timed fuze screen");
        };
        assert!(!state.scroll((20.0, 36.0), 1.0, false));
        assert!(state.scroll((45.0, 36.0), 1.0, false));
        assert_eq!(state.status()["value"], 5);
        for _ in 0..10 {
            assert!(!state.tick());
        }
        assert!(state.scroll((45.0, 36.0), 1.0, true));
        assert_eq!(state.status()["value"], 25);
        for _ in 0..19 {
            assert!(!state.tick());
        }
        assert!(state.tick());
        assert!(!state.tick());
        let payload = state.payload();
        assert_eq!(payload.channel, "createbigcannons:neoforge_packet");
        assert_eq!(payload.data, [7, 25]);
        state.set_data(1, 77);
        state.set_data(0, 25);
        assert_eq!(state.status()["server_value"], 25);
        assert!(state.select((137.0, 36.0)));
        assert_eq!(state.payload().data, [7, 0xef, 0x03]); // 495 ticks.
        assert!(cbc_fuzes::State::confirm_at((151.0, 64.0)));
        assert!(!cbc_fuzes::State::confirm_at((140.0, 64.0)));
    }

    fn open_ae2_processing_menu(id: &str, registry_id: i32, toolbox: Option<usize>) -> Menu {
        let mut extra = Writer::new();
        extra.string("appeng.menu.locator.BlockEntityLocator");
        extra.i64(pack_block_pos([-12, 74, 30]));
        extra.bool(false);
        let mut packet = Writer::new();
        packet.varint(27);
        packet.varint(registry_id);
        packet.nbt(&Tag::String(id.into()));
        packet.byte_array(&extra.data);
        let (open, extra) = advanced_open(&packet.data).unwrap();
        assert_eq!((open.container, open.menu), (27, registry_id));
        let target = block_position(extra);
        assert_eq!(target, Some([-12, 74, 30]));
        Menu::open(id, target, extra, toolbox).unwrap()
    }

    fn ae2_processing_payload(window: i32, write_fields: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut fields = Writer::new();
        write_fields(&mut fields);
        fields.varint(-1);
        let mut packet = Writer::new();
        packet.varint(window);
        packet.byte_array(&fields.data);
        packet.data
    }

    fn check_ae2_setting(action: ae2::Click, name: &str, backwards: bool) {
        let ae2::Click::Send("ae2:config_button", bytes) = action else {
            panic!("expected AE2 setting rotation");
        };
        let mut packet = Reader::new(&bytes);
        assert_eq!(packet.string(64).unwrap(), name);
        assert_eq!(packet.bool().unwrap(), backwards);
        assert_eq!(packet.remaining(), 0);
    }

    #[test]
    fn ae2_inscriber_opens_with_trailing_machine_slots_and_syncs_processing_settings() {
        let id = "ae2:inscriber";
        let mut menu = open_ae2_processing_menu(id, 107, None);
        assert_eq!(Menu::own_slots(id), Some(8));
        assert_eq!(menu.sync_contents_count(44), Some(8));
        assert_eq!(menu.slot_position(9), Some((8.0, 94.0)));
        for (wire, local) in [
            (0, 300),
            (3, 303),
            (4, 0),
            (39, 35),
            (40, 304),
            (41, 305),
            (42, 306),
            (43, 307),
        ] {
            assert_eq!(Menu::server_slot(id, wire), Some(local));
            assert_eq!(menu.incoming_slot(id, wire), Some(local));
            assert_eq!(menu.outgoing_slot(id, local), Some(wire));
        }
        assert_eq!(menu.incoming_slot(id, 44), None);
        assert_eq!(menu.slot_position(304), Some((39.0, 23.0)));
        assert_eq!(menu.slot_position(305), Some((39.0, 55.0)));
        assert_eq!(menu.slot_position(306), Some((63.0, 39.0)));
        assert_eq!(menu.slot_position(307), Some((113.0, 40.0)));
        let ae2::Click::Send("ae2:inventory_action", bytes) = menu.processing_move_region(id, 305)
        else {
            panic!("expected AE2 region move");
        };
        let mut action = Reader::new(&bytes);
        assert_eq!(action.varint().unwrap(), 14);
        assert_eq!(action.i32().unwrap(), 41);
        assert_eq!(action.i64().unwrap(), 0);
        assert_eq!(action.varint().unwrap(), 0);
        assert_eq!(action.remaining(), 0);

        let Menu::Ae2Machine(state) = &mut menu else {
            panic!("expected the Inscriber screen");
        };
        let update = ae2_processing_payload(27, |fields| {
            for (field, value) in [(0, 0), (1, 0), (5, 1), (6, 0), (7, 0), (8, 0), (9, 1)] {
                fields.i16(field);
                fields.i16(value);
            }
            for (field, value) in [(2, 211), (3, 106)] {
                fields.i16(field);
                fields.i32(value);
            }
        });
        assert!(!state.apply_payload(28, "ae2:", &update).unwrap());
        assert_eq!(state.status()["input_capacity"], 64);
        assert!(state.apply_payload(27, "ae2:", &update).unwrap());
        let status = state.status();
        assert_eq!(status["processing_time"], 106);
        assert_eq!(status["max_processing_time"], 211);
        assert_eq!(status["progress_percent"], 50);
        assert_eq!(status["separate_sides"], true);
        assert_eq!(status["auto_export"], true);
        assert_eq!(status["input_capacity"], 4);
        let data = state.processing().unwrap();
        for (point, button, name) in [
            ((-10.0, 10.0), 0, "inscriber_separate_sides"),
            ((-10.0, 33.0), 0, "auto_export"),
            ((-10.0, 55.0), 1, "inscriber_input_capacity"),
        ] {
            check_ae2_setting(data.click(point, button, &[]), name, button == 1);
        }
        assert_eq!(data.status(), status);
        assert_eq!(
            data.tooltip((40.0, 24.0), &[const { None }; 8], |_, fallback| fallback
                .into()),
            Some("Input (top)".into())
        );
        let malformed = ae2_processing_payload(27, |fields| {
            fields.i16(3);
            fields.i32(10);
            fields.i16(9);
            fields.i16(3);
        });
        assert!(state.apply_payload(27, "ae2:", &malformed).is_err());
        assert_eq!(state.status(), status);
    }

    #[test]
    fn ae2_molecular_assembler_maps_toolbox_grid_pattern_and_output_and_syncs_progress() {
        let id = "ae2:molecular_assembler";
        let mut menu = open_ae2_processing_menu(id, 132, Some(40));
        assert_eq!(Menu::own_slots(id), Some(16));
        assert_eq!(menu.sync_contents_count(61), Some(25));
        assert_eq!(menu.sync_contents_count(60), None);
        assert!(menu.slot_locked(504));
        assert!(!menu.slot_locked(0));
        assert_eq!(menu.slot_position(308), Some((211.0, 151.0)));
        assert_eq!(menu.slot_position(313), Some((175.0, 78.0)));
        for (wire, local, point) in [
            (14, 314, (29.0, 31.0)),
            (22, 322, (65.0, 67.0)),
            (23, 323, (126.0, 16.0)),
            (24, 324, (126.0, 49.0)),
            (25, 0, (8.0, 173.0)),
            (60, 35, (152.0, 151.0)),
        ] {
            assert_eq!(menu.incoming_slot(id, wire), Some(local));
            assert_eq!(menu.outgoing_slot(id, local), Some(wire));
            assert_eq!(menu.slot_position(local), Some(point));
        }
        assert_eq!(menu.incoming_slot(id, 61), None);
        assert!(matches!(
            menu.processing_move_region(id, 504),
            ae2::Click::Consumed
        ));
        assert_eq!(menu.sync_contents_count(52), Some(16));
        assert!(!menu.slot_locked(504));
        assert_eq!(menu.outgoing_slot(id, 315), Some(15));

        let Menu::Ae2Machine(state) = &mut menu else {
            panic!("expected the Molecular Assembler screen");
        };
        let update = ae2_processing_payload(27, |fields| {
            fields.i16(4);
            fields.i32(73);
        });
        assert!(state.apply_payload(27, "ae2:", &update).unwrap());
        let data = state.processing().unwrap();
        assert_eq!(data.status()["progress_percent"], 73);
        let mut slots = vec![None; 16];
        assert!(!data.slot_active(305, &slots));
        assert!(data.slot_active(314, &slots)); // Encoded pattern slot.
        slots[5] = Some(ItemStack::new("minecraft:iron_ingot", 1));
        assert!(data.slot_active(305, &slots));
        assert!(!data.slot_active(306, &slots));
        slots[14] = Some(ItemStack::new("ae2:crafting_pattern", 1));
        assert!(data.slot_active(306, &slots));
        assert_eq!(
            data.tooltip((148.0, 48.0), &[], |_, fallback| fallback.into()),
            Some("73%".into())
        );
        assert!(
            data.nodes((0.0, 0.0), &[], |_, fallback| fallback.into())
                .is_empty()
        );
        assert!(matches!(
            data.click((126.0, 16.0), 0, &[]),
            ae2::Click::Ignored
        ));
        assert!(
            state
                .apply_payload(27, "ae2:", &update[..update.len() - 1])
                .is_err()
        );
        assert_eq!(state.status()["progress_percent"], 73);
    }

    #[test]
    fn ae2_io_port_maps_both_cell_banks_and_gates_redstone_rotation_on_its_upgrade() {
        let id = "ae2:ioport";
        let mut menu = open_ae2_processing_menu(id, 138, Some(5));
        assert_eq!(Menu::own_slots(id), Some(15));
        assert_eq!(menu.sync_contents_count(60), Some(24));
        assert!(menu.slot_locked(5));
        for (wire, point) in [
            (12, (19.0, 17.0)),
            (17, (37.0, 53.0)),
            (18, (122.0, 17.0)),
            (23, (140.0, 53.0)),
        ] {
            assert_eq!(menu.slot_position(300 + wire), Some(point));
            assert_eq!(menu.incoming_slot(id, wire), Some(300 + wire));
            assert_eq!(menu.outgoing_slot(id, 300 + wire), Some(wire));
        }
        assert_eq!(menu.incoming_slot(id, 24), Some(0));
        assert_eq!(menu.incoming_slot(id, 59), Some(35));
        assert_eq!(menu.incoming_slot(id, 60), None);
        let mut slots = vec![None; menu.slot_count()];
        let toolbox = menu.incoming_slot(id, 0).unwrap() - 300;
        let upgrade = menu.incoming_slot(id, 9).unwrap() - 300;
        slots[toolbox] = Some(ItemStack::new("ae2:redstone_card", 1));

        let Menu::Ae2Machine(state) = &mut menu else {
            panic!("expected the ME IO Port screen");
        };
        let update = ae2_processing_payload(27, |fields| {
            for (field, ordinal) in [(0, 3), (2, 1), (3, 0)] {
                fields.i16(field);
                fields.i16(ordinal);
            }
        });
        assert!(state.apply_payload(27, "ae2:", &update).unwrap());
        assert_eq!(state.status()["operation_mode"], "FILL");
        assert_eq!(state.status()["fullness_mode"], "HALF");
        assert_eq!(state.status()["redstone_mode"], "SIGNAL_PULSE");
        let data = state.processing().unwrap();
        let redstone = (-10.0, 30.0);
        assert!(!data.contains_extension(redstone, &slots));
        assert!(matches!(
            data.click(redstone, 0, &slots),
            ae2::Click::Ignored
        ));
        assert_eq!(
            data.nodes((0.0, 0.0), &slots, |_, fallback| fallback.into())
                .len(),
            2
        );
        slots[upgrade] = slots[toolbox].take();
        assert!(data.contains_extension(redstone, &slots));
        check_ae2_setting(data.click(redstone, 1, &slots), "redstone_controlled", true);
        check_ae2_setting(data.click((-10.0, 10.0), 0, &slots), "fullness_mode", false);
        check_ae2_setting(data.click((81.0, 20.0), 0, &slots), "operation_mode", false);
        assert_eq!(
            data.tooltip((-10.0, 10.0), &slots, |_, fallback| fallback.into()),
            Some("Move Cells When (When work is done)".into())
        );
        assert!(matches!(
            data.click(redstone, 2, &slots),
            ae2::Click::Ignored
        ));
    }

    #[test]
    fn ae2_vibration_chamber_maps_toolbox_upgrades_player_and_fuel_in_wire_order() {
        let id = "ae2:vibrationchamber";
        let mut menu = Menu::open(id, None, &[], None).unwrap();
        assert_eq!(Menu::own_slots(id), Some(4));
        assert_eq!(menu.sync_contents_count(40), Some(4));
        for (wire, local) in [(0, 300), (2, 302), (3, 0), (38, 35), (39, 303)] {
            assert_eq!(menu.incoming_slot(id, wire), Some(local));
            assert_eq!(menu.outgoing_slot(id, local), Some(wire));
        }
        assert_eq!(menu.slot_position(303), Some((80.0, 37.0)));
        assert_eq!(menu.incoming_slot(id, 40), None);

        assert_eq!(menu.sync_contents_count(49), Some(13));
        menu.set_toolbox_slot(Some(40));
        assert!(menu.slot_locked(504));
        assert!(!menu.slot_locked(0));
        for (wire, local) in [
            (0, 300),
            (8, 308),
            (9, 309),
            (11, 311),
            (12, 0),
            (47, 35),
            (48, 312),
        ] {
            assert_eq!(menu.incoming_slot(id, wire), Some(local));
            assert_eq!(menu.outgoing_slot(id, local), Some(wire));
        }
        assert_eq!(menu.slot_position(312), Some((80.0, 37.0)));
        assert_eq!(menu.incoming_slot(id, 49), None);
        assert_eq!(menu.sync_contents_count(48), None);
        assert_eq!(menu.slot_count(), 13);
        assert_eq!(menu.sync_contents_count(40), Some(4));
        assert!(!menu.slot_locked(504));
    }

    #[test]
    fn ae2_anchor_has_no_slots_and_qnb_has_one_singularity_slot() {
        let id = "ae2:spatialanchor";
        let anchor = Menu::open(id, None, &[], None).unwrap();
        assert_eq!(Menu::own_slots(id), Some(0));
        assert_eq!(anchor.size(), (195.0, 100.0));
        assert_eq!(anchor.incoming_slot(id, 0), None);
        assert_eq!(anchor.outgoing_slot(id, 0), None);
        assert_eq!(anchor.slot_position(0), None);

        let id = "ae2:qnb";
        let qnb = Menu::open(id, None, &[], Some(0)).unwrap();
        assert_eq!(qnb.slot_count(), 1);
        assert_eq!(qnb.slot_position(300), Some((80.0, 37.0)));
        assert_eq!(qnb.incoming_slot(id, 0), Some(300));
        assert_eq!(qnb.outgoing_slot(id, 35), Some(36));
        assert_eq!(qnb.incoming_slot(id, 37), None);
    }
    #[test]
    fn custom_menu_slot_order_matches_server_indices() {
        for id in [farmers_delight::ID, apotheosis::ID, arcane_anvil::ID] {
            let own = Menu::own_slots(id).unwrap();
            assert_eq!(Menu::server_slot(id, own - 1), Some(299 + own));
            assert_eq!(Menu::server_slot(id, own), Some(9));
            assert_eq!(Menu::server_slot(id, own + 27), Some(0));
            assert_eq!(Menu::server_slot(id, own + 36), None);
        }
        assert_eq!(Menu::server_slot(ae2::ID, 5), Some(0));
        assert_eq!(Menu::server_slot(ae2::ID, 14), Some(9));
    }

    #[test]
    fn generic_menu_slots_above_two_hundred_avoid_equipment_ids() {
        let menu = "horizon:genericall_252";
        for index in [199, 200, 204, 251] {
            let local = own_slot_id(index);
            assert_eq!(own_slot_index(local), Some(index));
            assert_eq!(Game::menu_slot_index(menu, local), Some(index));
        }
        assert_eq!(Game::menu_slot_index(menu, 504), None);
        assert_eq!(Game::menu_slot_index(menu, own_slot_id(252)), None);
    }

    #[test]
    fn ae2_extra_toolbox_location_preserves_the_server_confirmed_layout() {
        let id = ae2_extra::CRAFTING_TERM_ID;
        let extra = ae2_extra::fixture_extra(id).unwrap();
        let without_toolbox = Menu::open(id, None, &extra, None).unwrap();
        let mut menu = Menu::open(id, None, &extra, Some(0)).unwrap();
        let count = without_toolbox.wire_slot_count();
        assert_eq!(
            menu.sync_contents_count(count),
            Some(without_toolbox.slot_count())
        );
        menu.set_toolbox_slot(Some(4));
        assert_eq!(menu.slot_count(), without_toolbox.slot_count());
        assert_eq!(menu.wire_slot_count(), count);
        for wire in 0..count {
            assert_eq!(
                menu.incoming_slot(id, wire),
                without_toolbox.incoming_slot(id, wire)
            );
        }
        assert!(!menu.slot_locked(4));
        assert_eq!(
            menu.sync_contents_count(count + 9),
            Some(without_toolbox.slot_count() + 9)
        );
        menu.set_toolbox_slot(Some(4));
        assert!(menu.slot_locked(4));
    }

    #[test]
    fn ae2_fixed_machines_use_wire_hotbar_first_and_priority_has_no_inventory() {
        for (id, own) in [
            ("ae2:drive", 10),
            ("ae2:condenser", 3),
            ("ae2:spatialioport", 2),
            ("ae2:me_chest", 1),
            ("ae2:skychest", 36),
            ("ae2:wireless_access_point", 3),
        ] {
            let menu = Menu::open(id, None, &[], None).unwrap();
            assert_eq!(menu.slot_count(), own);
            assert_eq!(menu.incoming_slot(id, own - 1), Some(299 + own));
            assert_eq!(menu.incoming_slot(id, own), Some(0));
            assert_eq!(menu.incoming_slot(id, own + 9), Some(9));
            assert_eq!(menu.outgoing_slot(id, 35), Some(own + 35));
        }
        let mut extra = Writer::new();
        extra.string("appeng.menu.locator.BlockEntityLocator");
        extra.i64(0);
        extra.bool(false);
        extra.varint(20);
        let menu = Menu::open("ae2:priority", None, &extra.data, None).unwrap();
        assert_eq!(menu.slot_count(), 0);
        assert_eq!(menu.incoming_slot("ae2:priority", 0), None);
        assert_eq!(menu.outgoing_slot("ae2:priority", 0), None);
        assert!(Menu::open("ae2:priority", None, &[], None).is_none());
    }

    #[test]
    fn supplementaries_menus_map_player_slots_after_the_reported_capacity() {
        for (id, capacity) in [
            ("supplementaries:lunch_basket", 6),
            ("supplementaries:sack", 9),
        ] {
            let mut extra = Writer::new();
            extra.bool(true);
            extra.i64(pack_block_pos([0, 64, 0]));
            extra.i32(capacity as i32);
            let menu = Menu::open(id, None, &extra.data, None).unwrap();
            assert_eq!(menu.slot_count(), capacity);
            assert_eq!(menu.incoming_slot(id, capacity - 1), Some(299 + capacity));
            assert_eq!(menu.incoming_slot(id, capacity), Some(9));
            assert_eq!(menu.incoming_slot(id, capacity + 27), Some(0));
            assert_eq!(menu.outgoing_slot(id, 35), Some(capacity + 26));
        }
    }

    #[test]
    fn supplementaries_sack_skips_locked_padding_on_the_wire() {
        let mut extra = Writer::new();
        extra.bool(true);
        extra.i64(pack_block_pos([0, 64, 0]));
        extra.i32(20);
        let id = "supplementaries:sack";
        let menu = Menu::open(id, None, &extra.data, None).unwrap();
        assert_eq!(menu.slot_count(), 20);
        assert_eq!(menu.incoming_slot(id, 19), Some(319));
        assert_eq!(menu.incoming_slot(id, 20), None);
        assert_eq!(menu.incoming_slot(id, 26), None);
        assert_eq!(menu.incoming_slot(id, 27), Some(9));
        assert_eq!(menu.outgoing_slot(id, 8), Some(62));
        assert_eq!(menu.outgoing_slot(id, 320), None);
    }

    #[test]
    fn ae2_layout_uses_the_contents_count_and_locks_inventory_hosts() {
        let mut locator = Writer::new();
        locator.string("appeng.menu.locator.InventoryItemLocator");
        locator.i32(4);
        locator.bool(false);
        locator.bool(false);
        let mut menu = Menu::open(ae2::WIRELESS_ID, None, &locator.data, None).unwrap();
        assert_eq!(menu.slot_count(), 2);
        assert_eq!(menu.incoming_slot(ae2::WIRELESS_ID, 2), Some(0));
        assert_eq!(menu.outgoing_slot(ae2::WIRELESS_ID, 4), Some(6));
        assert!(menu.slot_locked(4));
        assert_eq!(menu.sync_contents_count(47), Some(11));
        assert_eq!(menu.incoming_slot(ae2::WIRELESS_ID, 10), Some(310));
        assert_eq!(menu.incoming_slot(ae2::WIRELESS_ID, 11), Some(0));
        assert_eq!(menu.outgoing_slot(ae2::WIRELESS_ID, 35), Some(46));
        assert_eq!(menu.sync_contents_count(48), None);
        let chest = Menu::open(ae2::CHEST_ID, None, &[], None).unwrap();
        assert_eq!(chest.slot_count(), 0);
        assert_eq!(chest.incoming_slot(ae2::CHEST_ID, 0), Some(0));
        assert_eq!(chest.outgoing_slot(ae2::CHEST_ID, 35), Some(35));
        let mut block_locator = Writer::new();
        block_locator.string("appeng.menu.locator.BlockEntityLocator");
        block_locator.i64(pack_block_pos([104, 181, 82]));
        block_locator.bool(false);
        assert_eq!(block_position(&block_locator.data), Some([104, 181, 82]));
        let wired = Menu::open(ae2::ID, None, &[], Some(1)).unwrap();
        assert_eq!(wired.slot_count(), 14);
        assert!(wired.slot_locked(1));
        assert_eq!(wired.incoming_slot(ae2::ID, 14), Some(0));
    }

    #[test]
    fn ae2_portable_cells_keep_distinct_upgrade_counts_and_lock_their_host() {
        let mut locator = Writer::new();
        locator.string("appeng.menu.locator.InventoryItemLocator");
        locator.i32(40);
        for (id, upgrades) in [(ae2::PORTABLE_ITEM_ID, 4), (ae2::PORTABLE_FLUID_ID, 3)] {
            let mut menu = Menu::open(id, None, &locator.data, None).unwrap();
            assert_eq!(Menu::own_slots(id), Some(upgrades));
            assert!(menu.slot_locked(504));
            assert!(!menu.slot_locked(0));
            assert_eq!(menu.incoming_slot(id, upgrades - 1), Some(299 + upgrades));
            assert_eq!(menu.incoming_slot(id, upgrades), Some(0));
            assert_eq!(
                menu.sync_contents_count(9 + upgrades + 36),
                Some(9 + upgrades)
            );
            assert_eq!(menu.incoming_slot(id, 9 + upgrades), Some(0));
            assert_eq!(menu.outgoing_slot(id, 35), Some(9 + upgrades + 35));
        }
    }

    #[test]
    fn decodes_advanced_menu_without_truncating_data() {
        let mut writer = Writer::new();
        writer.varint(7);
        writer.varint(113);
        writer.nbt(&Tag::String("Cooking Pot".into()));
        writer.byte_array(&pack_block_pos([-17, 80, 28]).to_be_bytes());
        let (open, extra) = advanced_open(&writer.data).unwrap();
        assert_eq!(
            (open.container, open.menu, block_position(extra)),
            (7, 113, Some([-17, 80, 28]))
        );
        let mut writer = Writer::new();
        writer.u8(7);
        writer.i16(2);
        writer.varint(70123);
        assert_eq!(advanced_data(&writer.data).unwrap(), (7, 2, 70123));
        assert!(advanced_data(&writer.data[..4]).is_err());
    }

    fn completeness_extra_for(id: &str) -> Vec<u8> {
        if let Some(extra) = equipment_menus::fixture_extra(id)
            .or_else(|| magic_tech_menus::fixture_extra(id))
            .or_else(|| standard::fixture_extra(id))
            .or_else(|| ae2_extra::fixture_extra(id))
            .or_else(|| computercraft::fixture_extra(id))
            .or_else(|| create_menus::fixture_extra(id))
            .or_else(|| waystones::fixture_extra(id))
            .or_else(|| storage_menus::fixture_extra(id))
        {
            return extra;
        }
        let mut w = Writer::new();
        match id {
            "ae2:priority" => {
                w.string("appeng.menu.locator.BlockEntityLocator");
                w.i64(pack_block_pos([1, 64, 1]));
                w.bool(false);
                w.varint(5);
            }
            "ae2:networktool" | "ae2:quartzknife" => {
                w.string("appeng.menu.locator.InventoryItemLocator");
                w.i32(2);
                w.bool(false);
                w.bool(false);
            }
            "createfood:ration_box_item" | "createfood:cloth_sack_item" => {
                w.i32(2);
            }
            "titanium:addon_container" => {
                w.string("empty");
            }
            "kubejs:menu" => {
                for value in [176, 166, 8, 6] {
                    w.i16(value);
                }
                for value in [27, 9, 3] {
                    w.u8(value);
                }
                w.i16(8);
                w.i16(102);
            }
            _ if id.starts_with("ae2:") => {}
            "createbigcannons:set_timed_fuze"
            | "createbigcannons:set_proximity_fuze"
            | "createbigcannons:set_delayed_impact_fuze"
            | "createbigcannons:set_delayed_inertia_fuze" => {
                w.varint(10);
                w.varint(1);
                w.varint(1);
                w.varint(0);
                w.varint(0);
            }
            "supplementaries:lunch_basket" => {
                w.u8(1);
                w.i64(pack_block_pos([1, 64, 1]));
                w.i32(6);
            }
            "supplementaries:sack" => {
                w.u8(1);
                w.i64(pack_block_pos([1, 64, 1]));
                w.i32(9);
            }
            "waystones:waystone" => {
                w.i64(pack_block_pos([1, 64, 1]));
                w.uuid(1);
                w.string("waystones:waystone");
                w.nbt(&Tag::String("Home".into()));
                w.varint(0);
                w.string("minecraft:overworld");
                w.i64(0);
                w.varint(0);
                w.bool(false);
                w.varint(0);
                w.bool(false);
                w.i32(0);
                w.bool(false);
                w.varint(1);
                w.varint(0);
            }
            id if id.starts_with("waystones:") && id != "waystones:waystone_modifiers" => {
                w.bool(false);
                w.varint(0);
                w.varint(0);
                w.bool(false);
            }
            _ => {}
        }
        w.data
    }

    /// Every registered mod menu type of the locked pack.
    const ALL_157_MENUS: [&str; 157] = [
        "accessories:experimental_menu",
        "accessories:original_menu",
        "ae2:basic_cell_chest",
        "ae2:cellworkbench",
        "ae2:condenser",
        "ae2:controller_networkstatus",
        "ae2:craftamount",
        "ae2:craftconfirm",
        "ae2:craftingcpu",
        "ae2:craftingstatus",
        "ae2:craftingterm",
        "ae2:drive",
        "ae2:energy_level_emitter",
        "ae2:export_bus",
        "ae2:formationplane",
        "ae2:import_bus",
        "ae2:inscriber",
        "ae2:interface",
        "ae2:ioport",
        "ae2:item_terminal",
        "ae2:me_chest",
        "ae2:molecular_assembler",
        "ae2:networkstatus",
        "ae2:networktool",
        "ae2:pattern_provider",
        "ae2:patternaccessterminal",
        "ae2:patternterm",
        "ae2:portable_fluid_cell",
        "ae2:portable_item_cell",
        "ae2:priority",
        "ae2:qnb",
        "ae2:quartzknife",
        "ae2:set_stock_amount",
        "ae2:skychest",
        "ae2:spatialanchor",
        "ae2:spatialioport",
        "ae2:storage_level_emitter",
        "ae2:storagebus",
        "ae2:vibrationchamber",
        "ae2:wireless_access_point",
        "ae2:wirelesscraftingterm",
        "ae2:wirelessterm",
        "aether:accessories",
        "aether:altar",
        "aether:book_of_lore",
        "aether:freezer",
        "aether:incubator",
        "apotheosis:augmenting",
        "apotheosis:gem_case",
        "apotheosis:gem_cutting",
        "apotheosis:reforging",
        "apotheosis:salvage",
        "apothic_enchanting:enchanting_table",
        "apothic_enchanting:library",
        "apothic_enchanting:raven_enchanting_table",
        "ars_nouveau:storage_lectern",
        "cataclysm:weapon_fusion",
        "chipped:workbench",
        "computercraft:computer",
        "computercraft:disk_drive",
        "computercraft:pocket_computer_lectern",
        "computercraft:pocket_computer_no_term",
        "computercraft:printer",
        "computercraft:printout",
        "computercraft:turtle",
        "create:attribute_filter",
        "create:crafting_blueprint",
        "create:factory_panel_set_item",
        "create:filter",
        "create:linked_controller",
        "create:package_filter",
        "create:package_port",
        "create:redstone_requester",
        "create:schedule",
        "create:schematic_table",
        "create:schematicannon",
        "create:stock_keeper_category",
        "create:stock_keeper_request",
        "create:toolbox",
        "createbigcannons:autocannon_ammo_container",
        "createbigcannons:set_delayed_impact_fuze",
        "createbigcannons:set_delayed_inertia_fuze",
        "createbigcannons:set_proximity_fuze",
        "createbigcannons:set_timed_fuze",
        "createfood:cloth_sack",
        "createfood:cloth_sack_item",
        "createfood:ration_box",
        "createfood:ration_box_item",
        "createoreexcavation:vein_atlas",
        "curios:curios_container",
        "deep_aether:combiner_menu",
        "farmersdelight:cooking_pot",
        "graveyard:ossuary_screen_handler",
        "industrialforegoing:conveyor",
        "industrialforegoing:transporter",
        "irons_lib:transmog_menu",
        "irons_spellbooks:arcane_anvil_menu",
        "irons_spellbooks:inscription_table_menu",
        "irons_spellbooks:scroll_forge_menu",
        "kubejs:menu",
        "l2artifacts:augment",
        "l2artifacts:dissolve",
        "l2artifacts:filtered",
        "l2artifacts:recycle",
        "l2artifacts:shape",
        "l2artifacts:upgrade",
        "l2tabs:curios",
        "mahoutsukai:mystic_code_inventory",
        "mowziesmobs:sculptor_trade",
        "mowziesmobs:umvuthana_trade",
        "mowziesmobs:umvuthi_trade",
        "naturalist:elephant",
        "occultism:otherworld_butcher",
        "occultism:otherworld_miner",
        "occultism:ritual_satchel_t1",
        "occultism:ritual_satchel_t2",
        "occultism:satchel",
        "occultism:spirit",
        "occultism:spirit_transporter",
        "occultism:stable_wormhole",
        "occultism:storage_controller",
        "occultism:storage_remote",
        "pipez:extract",
        "pipez:filter",
        "simulated:linked_typewriter",
        "solsrelicsystem:aster_table",
        "sophisticatedbackpacks:backpack",
        "sophisticatedbackpacks:settings",
        "supplementaries:cannon",
        "supplementaries:lunch_basket",
        "supplementaries:notice_board",
        "supplementaries:present",
        "supplementaries:pulley_block",
        "supplementaries:red_merchant",
        "supplementaries:sack",
        "supplementaries:safe",
        "supplementaries:trapped_present",
        "titanium:addon_container",
        "toms_storage:crafting_terminal",
        "toms_storage:filing_cabinet",
        "toms_storage:inventory_configurator",
        "toms_storage:inventory_link",
        "toms_storage:item_filter",
        "toms_storage:level_emitter",
        "toms_storage:storage_terminal",
        "toms_storage:tag_item_filter",
        "twilightforest:uncrafting",
        "waystones:admin_selection",
        "waystones:inventory_selection",
        "waystones:portal_scroll_selection",
        "waystones:portstone_selection",
        "waystones:sharestone_selection",
        "waystones:warp_scroll_selection",
        "waystones:warp_stone_selection",
        "waystones:waystone",
        "waystones:waystone_modifiers",
        "waystones:waystone_selection",
    ];

    #[test]
    fn all_157_menus_open_and_round_trip() {
        let uniq: std::collections::BTreeSet<&str> = ALL_157_MENUS.into_iter().collect();
        assert_eq!(uniq.len(), 157);
        for id in ALL_157_MENUS {
            let extra = completeness_extra_for(id);
            let menu = Menu::open(id, Some([1, 64, 1]), &extra, Some(0))
                .unwrap_or_else(|| panic!("Menu::open returned None for {id}"));
            let (w, h) = menu.size();
            assert!(w > 0.0 && h > 0.0, "invalid size for {id}: {w}x{h}");
            for wire in 0..menu.wire_slot_count() {
                if let Some(internal) = menu.incoming_slot(id, wire) {
                    assert_eq!(
                        menu.outgoing_slot(id, internal),
                        Some(wire),
                        "slot round-trip mismatch on {id} wire={wire} internal={internal}"
                    );
                }
            }
        }
    }

    fn menu_family(menu: &Menu) -> &'static str {
        match menu {
            Menu::Storage(_) => "ae2-storage",
            Menu::Ae2Machine(_) => "ae2-machine",
            Menu::Ae2Extra(_) => "ae2-extra",
            Menu::Cooking(..) => "farmersdelight",
            Menu::Reforging(_) => "apotheosis",
            Menu::ArcaneAnvil => "arcane-anvil",
            Menu::CbcFuze(_) => "cbc-fuze",
            Menu::Supplementaries(_) => "supplementaries",
            Menu::Waystones(_) => "waystones",
            Menu::Standard(_) => "standard",
            Menu::Create(_) => "create",
            Menu::ComputerCraft(_) => "computercraft",
            Menu::StorageMenu(_) => "storage",
            Menu::Equipment(_) => "equipment",
            Menu::MagicTech(_) => "magic-tech",
        }
    }

    /// One smoke row for one menu type: it opens, has a size, and every wire slot it maps
    /// comes back to the same wire slot. The placed slot count is reported, not asserted.
    fn menu_smoke_row(id: &str) -> std::result::Result<Value, String> {
        let extra = completeness_extra_for(id);
        let menu = Menu::open(id, Some([1, 64, 1]), &extra, Some(0))
            .ok_or_else(|| "Menu::open returned None".to_string())?;
        let (w, h) = menu.size();
        if !(w > 0.0 && h > 0.0) {
            return Err(format!("invalid size {w}x{h}"));
        }
        let wire_slots = menu.wire_slot_count();
        let mut mapped_slots = 0;
        for wire in 0..wire_slots {
            if let Some(internal) = menu.incoming_slot(id, wire) {
                if menu.outgoing_slot(id, internal) != Some(wire) {
                    return Err(format!(
                        "slot round-trip mismatch wire={wire} internal={internal}"
                    ));
                }
                mapped_slots += 1;
            }
        }
        let slots = menu.slot_count();
        let placed_slots = (0..slots)
            .filter(|&slot| menu.slot_position(slot).is_some())
            .count();
        Ok(json!({
            "id": id,
            "ok": true,
            "family": menu_family(&menu),
            "size": [w, h],
            "wire_slots": wire_slots,
            "mapped_slots": mapped_slots,
            "slots": slots,
            "placed_slots": placed_slots,
        }))
    }

    /// Per-type report for all 157 menu types: a broken type is listed by name instead of
    /// hiding the types after it. With HORIZON_MENU_SMOKE_JSON set, the rows are written there
    /// (the fast CI turns them into a table and an artifact).
    #[test]
    fn menu_smoke_reports_every_type_by_name() {
        let mut rows = Vec::with_capacity(ALL_157_MENUS.len());
        let mut failed = Vec::new();
        for id in ALL_157_MENUS {
            let row = match std::panic::catch_unwind(|| menu_smoke_row(id)) {
                Ok(Ok(row)) => row,
                Ok(Err(error)) => json!({"id": id, "ok": false, "error": error}),
                Err(_) => json!({"id": id, "ok": false, "error": "panicked"}),
            };
            if row["ok"].as_bool() != Some(true) {
                failed.push(id);
            }
            rows.push(row);
        }
        assert_eq!(rows.len(), 157);
        if let Some(path) = std::env::var_os("HORIZON_MENU_SMOKE_JSON") {
            let report = json!({"total": rows.len(), "failed": failed, "menus": rows});
            std::fs::write(path, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
        }
        assert!(failed.is_empty(), "menu smoke failed for {failed:?}");
    }

    #[test]
    fn mod_menu_channels_are_recognized() {
        for ch in [
            "ae2:pattern_access_terminal",
            "ae2:craft_confirm_plan",
            "waystones:waystone_groups",
            "create:logistics_stock_response",
            "createoreexcavation:veins_info",
            "computercraft:computer_terminal",
            "toms_storage:data",
            "ars_nouveau:server_to_client_storage",
            "occultism:update_stacks",
            "curios:server_page",
            "sophisticatedbackpacks:backpack_contents",
            "apothic_enchanting:stats",
            "solsrelicsystem:milestone_upgrade",
            "industrialforegoing:conveyor_splitting_sync_entity",
            "twilightforest:sync_uncrafting_config",
        ] {
            assert!(horizon_client::net::is_mod_menu_channel(ch), "missing {ch}");
        }
        assert!(!horizon_client::net::is_mod_menu_channel("minecraft:brand"));
    }

    #[test]
    fn placebo_registry_sync_and_gem_case_channels_are_recognized_exactly() {
        for ch in [
            "placebo:reload_sync_start",
            "placebo:reload_sync_content",
            "placebo:reload_sync_end",
            "neoforge:registry_data_map_sync",
            "apotheosis:gem_case_select",
        ] {
            assert!(horizon_client::net::is_mod_menu_channel(ch), "missing {ch}");
        }
        for ch in [
            "placebo:reload_sync",
            "placebo:reload_sync_other",
            "neoforge:registry_data_map",
            "neoforge:registry_data_map_sync_extra",
            "apotheosis:gem_case",
            "apotheosis:gem_case_select_extra",
        ] {
            assert!(
                !horizon_client::net::is_mod_menu_channel(ch),
                "unexpected {ch}"
            );
        }
    }
}
