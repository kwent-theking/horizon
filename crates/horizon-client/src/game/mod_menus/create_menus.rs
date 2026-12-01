//! Create, Create: Big Cannons (ammo container), Create Ore Excavation, and
//! Simulated (linked typewriter) menus.

use super::ae2::Click;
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
use serde_json::{Value, json};

pub(super) const LOGISTICS_STOCK_RESPONSE_CHANNEL: &str = "create:logistics_stock_response";
pub(super) const VEINS_INFO_CHANNEL: &str = "createoreexcavation:veins_info";
pub(super) const REDSTONE_REQUESTER_EFFECT_CHANNEL: &str = "create:redstone_requester_effect";

const CLEAR_CONTAINER_CHANNEL: &str = "create:clear_container";
const TOOLBOX_DISPOSE_ALL_CHANNEL: &str = "create:toolbox_dispose_all";
const LOGISTICS_STOCK_REQUEST_CHANNEL: &str = "create:logistics_stock_request";
const LOCK_STOCK_KEEPER_CHANNEL: &str = "create:lock_stock_keeper";
const CBC_NEOFORGE_CHANNEL: &str = "createbigcannons:neoforge_packet";
const ATLAS_CLICK_CHANNEL: &str = "createoreexcavation:atlas_click";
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

    fn hotbar_first(self) -> bool {
        matches!(self, Self::LinkedTypewriter)
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::SchematicTable => (214.0, 212.0),
            Self::Schematicannon => (214.0, 244.0),
            Self::Filter => (214.0, 206.0),
            Self::AttributeFilter => (224.0, 192.0),
            Self::PackageFilter => (216.0, 186.0),
            Self::CraftingBlueprint | Self::LinkedController => (176.0, 216.0),
            Self::Toolbox => (176.0, 248.0),
            Self::Schedule => (214.0, 224.0),
            Self::StockKeeperCategory => (196.0, 190.0),
            Self::StockKeeperRequest => (226.0, 200.0),
            Self::PackagePort => (214.0, 192.0),
            Self::RedstoneRequester => (214.0, 226.0),
            Self::FactoryPanelSetItem => (188.0, 196.0),
            Self::AutocannonAmmoContainer => (176.0, 188.0),
            Self::LinkedTypewriter => (236.0, 160.0),
            Self::VeinAtlas => (220.0, 176.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    pos_raw: Option<i64>,
    pos: Option<[i32; 3]>,
    panel_slot: Option<i32>,
    is_admin: bool,
    is_locked: bool,
    is_creative: bool,
    tracer_spacing: i32,
    vein_data: [i32; 3],
    stock_response_batches: usize,
    stock_item_count: usize,
    stock_response_complete: bool,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut pos_raw = None;
        let mut pos = None;
        let mut panel_slot = None;
        let mut is_admin = false;
        let mut is_locked = false;
        let mut is_creative = false;
        let mut tracer_spacing = 1;

        match variant {
            Variant::SchematicTable
            | Variant::Schematicannon
            | Variant::Toolbox
            | Variant::LinkedTypewriter => {
                if !extra.is_empty() {
                    let raw = r.i64()?;
                    pos_raw = Some(raw);
                    pos = Some(unpack_block_pos(raw));
                    if r.remaining() > 0 {
                        let _ = r.nbt()?;
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlockEntity menu extra data"));
                    }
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
            | Variant::LinkedController
            | Variant::Schedule => {
                if !extra.is_empty() {
                    let _ = decode_slot_767(&mut r)?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing HeldItemGhostItemMenu extra data"));
                    }
                }
            }
            Variant::CraftingBlueprint => {
                if !extra.is_empty() {
                    let _entity = r.varint()?;
                    let _section = r.varint()?;
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlueprintMenu extra data"));
                    }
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
                if !extra.is_empty() {
                    is_creative = r.bool()?;
                    tracer_spacing = r.varint()?.clamp(MIN_TRACER_SPACING, MAX_TRACER_SPACING);
                    if r.bool()? {
                        let raw = r.i64()?;
                        pos_raw = Some(raw);
                        pos = Some(unpack_block_pos(raw));
                    } else {
                        let _ = decode_slot_767(&mut r)?;
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing AutocannonAmmoContainer extra data"));
                    }
                }
            }
            Variant::VeinAtlas => {
                if !extra.is_empty() {
                    return Err(Error::new("unexpected extra bytes on vein_atlas"));
                }
            }
        }

        Ok(Self {
            variant,
            pos_raw,
            pos,
            panel_slot,
            is_admin,
            is_locked,
            is_creative,
            tracer_spacing,
            vein_data: [0; 3],
            stock_response_batches: 0,
            stock_item_count: 0,
            stock_response_complete: false,
        })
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
                Variant::AttributeFilter => (51.0, 107.0, 165.0),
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
            Variant::Schedule => [Some((54.0, 88.0)), Some((74.0, 88.0))][own],
            Variant::StockKeeperCategory => Some((16.0, 24.0)),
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
            Variant::Filter
            | Variant::AttributeFilter
            | Variant::PackageFilter
            | Variant::CraftingBlueprint
            | Variant::LinkedController
            | Variant::Schedule
            | Variant::RedstoneRequester
            | Variant::FactoryPanelSetItem => &[("clear", "Clear")],
            Variant::Toolbox => &[("dispose", "Deposit All")],
            Variant::StockKeeperRequest => &[("refresh", "Refresh"), ("lock", "Toggle Lock")],
            Variant::AutocannonAmmoContainer => &[("spacing_dec", "-"), ("spacing_inc", "+")],
            Variant::VeinAtlas => &[("toggle", "Toggle Vein")],
            Variant::LinkedTypewriter => &[("disconnect", "Disconnect")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 76.0, 18.0 + idx as f32 * 18.0, 68.0, 15.0]
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if button != 0 {
            return Click::Ignored;
        }
        for (idx, &(action, _)) in self.buttons().iter().enumerate() {
            if contains(self.button_rect(idx), point) {
                return match action {
                    "clear" => Click::Send(CLEAR_CONTAINER_CHANNEL, Vec::new()),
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
                        let mut w = Writer::new();
                        w.varint(0); // Option::TOGGLE_HIDE
                        w.bool(false);
                        w.varint(0);
                        Click::Send(ATLAS_CLICK_CHANNEL, w.data)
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
                let count = r.count(r.remaining())?;
                for _ in 0..count {
                    let _ = decode_slot_767(&mut r)?;
                    let _amt = r.varint()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing logistics_stock_response bytes"));
                }
                if self.stock_response_complete {
                    self.stock_response_batches = 0;
                    self.stock_item_count = 0;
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

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "pos": self.pos,
            "panel_slot": self.panel_slot,
            "admin": self.is_admin,
            "locked": self.is_locked,
            "tracer_spacing": self.tracer_spacing,
            "stock_batches": self.stock_response_batches,
            "stock_items": self.stock_item_count,
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        self.buttons()
            .iter()
            .enumerate()
            .map(|(idx, (id, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{id}", self.variant.id()),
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
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Variant::from_id(id).map(tests::extra_for)
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;

    pub(super) fn extra_for(v: Variant) -> Vec<u8> {
        let mut w = Writer::new();
        match v {
            Variant::SchematicTable
            | Variant::Schematicannon
            | Variant::Toolbox
            | Variant::LinkedTypewriter
            | Variant::StockKeeperCategory
            | Variant::PackagePort
            | Variant::RedstoneRequester => w.i64(pack_block_pos([1, 64, 1])),
            Variant::Filter
            | Variant::AttributeFilter
            | Variant::PackageFilter
            | Variant::LinkedController
            | Variant::Schedule => w.varint(0),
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
}
