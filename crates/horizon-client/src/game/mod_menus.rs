//! Client screens for menus whose control data or slot order differs from vanilla.

use super::{Game, Screen};
use horizon_client::widgets::{Kind, Node};
use horizon_client::{hud::HudBatch, items::ItemStack, text::Text};
use horizon_protocol::{
    Result,
    buf::{Reader, unpack_block_pos},
    item::{decode_slot_767, skip_component_patch_767},
    packets::{configuration::CustomPayload, play},
};
use horizon_world::nbt::Tag;
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

mod ae2;
mod ae2_machines;
mod ae2_network_machines;
mod ae2_processing;
mod apotheosis;
mod arcane_anvil;
mod farmers_delight;
mod supplementaries;

pub(super) enum Menu {
    Storage(ae2::State),
    Ae2Machine(ae2_machines::State),
    Cooking(farmers_delight::State, Option<[i32; 3]>),
    Reforging(apotheosis::State),
    ArcaneAnvil,
    Supplementaries(supplementaries::State),
}

impl Menu {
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
        if let Some(state) = supplementaries::State::open(id, extra) {
            return Some(Self::Supplementaries(state));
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
        Some(match id {
            farmers_delight::ID => farmers_delight::OWN_SLOTS,
            apotheosis::ID => apotheosis::OWN_SLOTS,
            arcane_anvil::ID => arcane_anvil::OWN_SLOTS,
            _ => return None,
        })
    }

    pub(super) fn server_slot(id: &str, slot: usize) -> Option<usize> {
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
            Some(300 + slot)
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
            Self::Cooking(..) => farmers_delight::OWN_SLOTS,
            Self::Reforging(_) => apotheosis::OWN_SLOTS,
            Self::ArcaneAnvil => arcane_anvil::OWN_SLOTS,
            Self::Supplementaries(state) => state.slot_count(),
        }
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match self {
            Self::Storage(state) => state.sync_contents_count(count),
            Self::Ae2Machine(state) => state.sync_contents_count(count),
            _ => None,
        }
    }

    pub(super) fn set_toolbox_slot(&mut self, slot: Option<usize>) {
        match self {
            Self::Storage(state) => state.set_toolbox_slot(slot),
            Self::Ae2Machine(state) => state.set_toolbox_slot(slot),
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
            Self::Supplementaries(state) => {
                let wire_own = state.wire_slots();
                if (state.slot_count()..wire_own).contains(&wire_slot) {
                    None
                } else {
                    Self::map_slot(wire_own, wire_slot, false)
                }
            }
            _ => Self::server_slot(id, wire_slot),
        }
    }

    pub(super) fn outgoing_slot(&self, id: &str, internal: usize) -> Option<usize> {
        let wire_own = match self {
            Self::Supplementaries(state) => state.wire_slots(),
            _ => self.slot_count(),
        };
        (0..wire_own + 36).find(|&wire| self.incoming_slot(id, wire) == Some(internal))
    }

    pub(super) fn slot_locked(&self, internal: usize) -> bool {
        match self {
            Self::Storage(state) => state.slot_locked(internal),
            Self::Ae2Machine(state) => state.slot_locked(internal),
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
            | Self::ArcaneAnvil
            | Self::Supplementaries(_) => {}
            Self::Cooking(state, _) => state.set_data(index, value),
            Self::Reforging(state) => state.set_data(index, value),
        }
    }

    fn size(&self) -> (f32, f32) {
        match self {
            Self::Storage(state) => state.size(),
            Self::Ae2Machine(state) => state.size(),
            Self::Cooking(..) => farmers_delight::SIZE,
            Self::Reforging(_) => apotheosis::SIZE,
            Self::ArcaneAnvil => arcane_anvil::SIZE,
            Self::Supplementaries(_) => supplementaries::SIZE,
        }
    }

    fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        match self {
            Self::Storage(state) => state.slot_position(slot),
            Self::Ae2Machine(state) => state.slot_position(slot),
            Self::Cooking(..) => farmers_delight::slot_position(slot),
            Self::Reforging(_) => apotheosis::slot_position(slot),
            Self::ArcaneAnvil => arcane_anvil::slot_position(slot),
            Self::Supplementaries(state) => state.slot_position(slot),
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
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu()
            && let Some(data) = state.processing()
        {
            let items = self.mod_menu_slots();
            slots.retain(|&slot| data.slot_active(slot, items));
        }
    }

    pub(super) fn mod_menu_hides_inventory(&self) -> bool {
        matches!(self.mod_menu(), Some(Menu::Ae2Machine(state)) if !state.kind().has_inventory())
    }

    pub(super) fn mod_menu_contains_extension(&self, point: (f32, f32)) -> bool {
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
            Menu::Storage(state) => {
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
            Menu::Ae2Machine(state) => status["ae2_machine"] = state.status(),
            Menu::Cooking(state, target) => {
                status["cook_times"] = json!(state.cook_times());
                status["heated"] = json!(self.cooking_pot_heated(*target));
            }
            Menu::Reforging(state) => status["reforging_costs"] = json!(state.base_costs()),
            Menu::ArcaneAnvil | Menu::Supplementaries(_) => {}
        }
        status
    }

    pub(super) fn mod_menu_nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu() {
            if let Some(data) = state.processing() {
                return data.nodes((ox, oy), self.mod_menu_slots(), |key, fallback| {
                    self.translate(key, fallback)
                });
            }
            return state.nodes((ox, oy), self.has_shift_down() || self.has_control_down());
        }
        let Some(Menu::Storage(state)) = self.mod_menu() else {
            return Vec::new();
        };
        let [x, y, w, h] = ae2::SEARCH;
        let search = Node {
            id: "ae2-search".into(),
            kind: Kind::Button,
            label: Some(self.translate("horizon.menu.ae2.search", "Search ME storage")),
            rect: [ox + x, oy + y, w, h],
            enabled: true,
        };
        std::iter::once(search)
            .chain(
                state
                    .visible_entries()
                    .enumerate()
                    .map(|(index, ((x, y), entry))| Node {
                        id: format!("ae2-entry-{index}"),
                        kind: Kind::Button,
                        label: Some(entry.key.name.clone()),
                        rect: [ox + x, oy + y, 16.0, 16.0],
                        enabled: true,
                    }),
            )
            .collect()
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
        match menu {
            Menu::Storage(state) => {
                state.draw(batch, atlas, origin, &title);
                for ((x, y), entry) in state.visible_entries() {
                    if let Some(stack) = self.to_stack(&entry.key.item) {
                        self.draw_item(batch, &stack, ox + x, oy + y);
                    }
                }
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
            Menu::Supplementaries(state) => state.draw(batch, atlas, origin, &title, &inventory),
        }
        if matches!(self.mod_menu(), Some(Menu::Cooking(..))) && self.slot_view(307).is_none() {
            farmers_delight::draw_empty_container_slot(batch, &self.gui.atlas, origin);
        }
        true
    }

    pub(super) fn draw_mod_menu_overlay(&self, batch: &mut HudBatch, origin: (f32, f32)) {
        match self.mod_menu() {
            Some(Menu::Storage(state)) => state.draw_overlay(
                batch,
                &self.gui.atlas,
                origin,
                (self.cursor.0 - origin.0, self.cursor.1 - origin.1),
            ),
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
        let id = self.remote_menu_id();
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
        if let Some(Menu::Storage(state)) = &mut menu {
            let result = state.apply_payload(id, channel, bytes, |kind, reader| {
                self.decode_storage_key(kind, reader)
            });
            if let Err(err) = result
                && state.record_decode_error()
            {
                log::warn!("AE2 terminal payload {channel}: {err}");
            }
        }
        if let Some(remote) = self.remote.as_mut() {
            remote.mod_menu = menu;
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
            _ => {}
        }
    }

    pub(super) fn mod_menu_key(&mut self, key: KeyCode) -> bool {
        if !self.mod_menu_focus() {
            return false;
        }
        let control = self.has_control_down();
        let id = self.remote_menu_id();
        if let Some(Menu::Ae2Machine(state)) = self.mod_menu_mut() {
            let action = state.key(key, control, id);
            return self.send_storage_action(action);
        }
        let Some(Menu::Storage(state)) = self.mod_menu_mut() else {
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

    pub(super) fn mod_menu_press(&mut self, button: u8) -> bool {
        let Some(pos) = self.mod_menu_mouse() else {
            return false;
        };
        let shift = self.has_shift_down();
        let space = self.physical_keys.contains(&KeyCode::Space);
        let carried = self.carried.is_some();
        let creative = self.creative;
        let id = self.remote_menu_id();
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
        let Some(Menu::Storage(state)) = self.mod_menu_mut() else {
            return false;
        };
        let action = state.click(pos, button, shift, space, carried, creative, id);
        self.send_storage_action(action)
    }

    pub(super) fn mod_menu_drag(&mut self) {
        if let Some((_, y)) = self.mod_menu_mouse()
            && let Some(Menu::Storage(state)) = self.mod_menu_mut()
        {
            state.drag_scrollbar(y);
        }
    }

    pub(super) fn mod_menu_release(&mut self) {
        if let Some(Menu::Storage(state)) = self.mod_menu_mut() {
            state.release_scrollbar();
        }
    }

    pub(super) fn mod_menu_scroll(&mut self, delta: f32) -> bool {
        let Some(pos) = self.mod_menu_mouse() else {
            return false;
        };
        let shift = self.has_shift_down();
        let id = self.remote_menu_id();
        let Some(Menu::Storage(state)) = self.mod_menu_mut() else {
            return false;
        };
        let action = state.wheel(pos, delta.round().clamp(-8.0, 8.0) as i32, shift, id);
        self.send_storage_action(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::{Writer, pack_block_pos};
    use horizon_world::nbt::Tag;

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
}
