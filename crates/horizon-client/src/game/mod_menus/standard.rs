//! Table-driven support for modded container menus with standard slot layouts,
//! `DataSlot`s, `ContainerButtonClick`, and simple `OpenScreen` extra data.

use super::{
    ae2_machines::{contains, recessed_panel},
    equipment_menus::{own_slot_id, own_slot_index},
};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, unpack_block_pos},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExtraCodec {
    /// Empty or ignored extra data.
    Empty,
    /// Fixed 8-byte BlockPos (i64).
    BlockPos,
    /// Optional 8-byte BlockPos (either 0 or 8 bytes) or arbitrary ignored bytes.
    OptionalBlockPos,
    /// Fixed 4-byte i32.
    I32,
    /// BlockPos + Direction(VarInt).
    BlockPosDirection,
    /// BlockPos + Direction(VarInt) + Index(i32).
    PipezExtract,
    /// Titanium LocatorInstance.
    TitaniumLocator,
    /// Createfood BlockPos or i32 already covered above; Autocannon ammo container.
    AutocannonAmmo,
    /// VarInt selected_slot + UUID (16 bytes).
    OccultismSatchel,
    /// Moonlight TileOrEntityTarget: bool (true => i64 BlockPos, false => VarInt entityId).
    MoonlightTarget,
    /// KubeJSGUI dynamically sized layout.
    KubeJs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayerOrder {
    /// No player inventory slots in this menu.
    None,
    /// Standard 27 main (9..35) then 9 hotbar (0..8) AFTER `own` slots.
    OwnThenMainHotbar,
    /// Standard 27 main (9..35) then 9 hotbar (0..8) BEFORE `own` slots.
    MainHotbarThenOwn,
    /// 9 hotbar (0..8) then 27 main (9..35) BEFORE `own` slots.
    HotbarMainThenOwn,
    /// Own slots split: `before` own slots, then 36 main+hotbar, then `after` own slots.
    SplitOwnMainHotbar { before: usize, after: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SlotRect {
    pub(super) x: i16,
    pub(super) y: i16,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Spec {
    pub(super) id: &'static str,
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) own_slots: usize,
    pub(super) dynamic_own: bool,
    pub(super) data_slots: usize,
    pub(super) order: PlayerOrder,
    pub(super) extra: ExtraCodec,
    pub(super) player_x: f32,
    pub(super) main_y: f32,
    pub(super) hotbar_y: f32,
    pub(super) own_coords: &'static [SlotRect],
    pub(super) buttons: &'static [(i32, &'static str)],
}

const fn s(x: i16, y: i16) -> SlotRect {
    SlotRect { x, y }
}

const FURNACE_SLOTS: [SlotRect; 3] = [s(56, 17), s(56, 53), s(116, 35)];
const INCUBATOR_SLOTS: [SlotRect; 2] = [s(73, 17), s(73, 53)];
const COMBINER_SLOTS: [SlotRect; 4] = [s(57, 17), s(80, 17), s(103, 17), s(80, 53)];
const ANVIL3_SLOTS: [SlotRect; 3] = [s(27, 47), s(76, 47), s(134, 47)];
const OSSUARY_SLOTS: [SlotRect; 2] = [s(20, 33), s(143, 33)];
const UMVUTHANA_SLOTS: [SlotRect; 2] = [s(80, 54), s(133, 54)];
const SINGLE_69_54: [SlotRect; 1] = [s(69, 54)];
const RATION_SLOTS: [SlotRect; 5] = [s(44, 35), s(62, 35), s(80, 35), s(98, 35), s(116, 35)];
const CLOTH_SLOTS: [SlotRect; 4] = [s(71, 25), s(89, 25), s(71, 43), s(89, 43)];
const PULLEY_SLOTS: [SlotRect; 1] = [s(79, 39)];
const BOOK_OF_LORE_SLOTS: [SlotRect; 1] = [s(83, 63)];
const SHULKER_SLOTS: [SlotRect; 27] = {
    let mut out = [s(0, 0); 27];
    let mut i = 0;
    while i < 27 {
        out[i] = s(8 + (i % 9) as i16 * 18, 18 + (i / 9) as i16 * 18);
        i += 1;
    }
    out
};
const ELEPHANT_SLOTS: [SlotRect; 27] = {
    let mut out = [s(0, 0); 27];
    let mut i = 0;
    while i < 25 {
        out[i] = s(80 + (i % 5) as i16 * 18, 18 + (i / 5) as i16 * 18);
        i += 1;
    }
    out[25] = s(8, 90);
    out[26] = s(26, 90);
    out
};

pub(super) const SPECS: &[Spec] = &[
    // Aether
    Spec {
        id: "aether:altar",
        width: 176.0,
        height: 166.0,
        own_slots: 3,
        dynamic_own: false,
        data_slots: 4,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &FURNACE_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "aether:freezer",
        width: 176.0,
        height: 166.0,
        own_slots: 3,
        dynamic_own: false,
        data_slots: 4,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &FURNACE_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "aether:incubator",
        width: 176.0,
        height: 166.0,
        own_slots: 2,
        dynamic_own: false,
        data_slots: 7,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &INCUBATOR_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "aether:book_of_lore",
        width: 256.0,
        height: 199.0,
        own_slots: 1,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 48.0,
        main_y: 113.0,
        hotbar_y: 171.0,
        own_coords: &BOOK_OF_LORE_SLOTS,
        buttons: &[],
    },
    // Deep Aether
    Spec {
        id: "deep_aether:combiner_menu",
        width: 176.0,
        height: 166.0,
        own_slots: 4,
        dynamic_own: false,
        data_slots: 2,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &COMBINER_SLOTS,
        buttons: &[],
    },
    // Cataclysm
    Spec {
        id: "cataclysm:weapon_fusion",
        width: 176.0,
        height: 166.0,
        own_slots: 3,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &ANVIL3_SLOTS,
        buttons: &[],
    },
    // Graveyard
    Spec {
        id: "graveyard:ossuary_screen_handler",
        width: 176.0,
        height: 166.0,
        own_slots: 2,
        dynamic_own: false,
        data_slots: 1,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &OSSUARY_SLOTS,
        buttons: &[
            (0, "Carve #1"),
            (1, "Carve #2"),
            (2, "Carve #3"),
            (3, "Carve #4"),
        ],
    },
    // Mowzie's Mobs
    Spec {
        id: "mowziesmobs:umvuthana_trade",
        width: 176.0,
        height: 166.0,
        own_slots: 2,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &UMVUTHANA_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "mowziesmobs:umvuthi_trade",
        width: 176.0,
        height: 166.0,
        own_slots: 1,
        dynamic_own: true,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &SINGLE_69_54,
        buttons: &[],
    },
    Spec {
        id: "mowziesmobs:sculptor_trade",
        width: 176.0,
        height: 166.0,
        own_slots: 1,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &SINGLE_69_54,
        buttons: &[],
    },
    // Naturalist
    Spec {
        id: "naturalist:elephant",
        width: 176.0,
        height: 204.0,
        own_slots: 27,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 122.0,
        hotbar_y: 180.0,
        own_coords: &ELEPHANT_SLOTS,
        buttons: &[],
    },
    // Supplementaries standard block containers
    Spec {
        id: "supplementaries:safe",
        width: 176.0,
        height: 166.0,
        own_slots: 27,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::MoonlightTarget,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &SHULKER_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "supplementaries:pulley_block",
        width: 176.0,
        height: 166.0,
        own_slots: 1,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::Empty,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &PULLEY_SLOTS,
        buttons: &[],
    },
    // Create Food
    Spec {
        id: "createfood:ration_box",
        width: 176.0,
        height: 166.0,
        own_slots: 5,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::BlockPos,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &RATION_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "createfood:ration_box_item",
        width: 176.0,
        height: 166.0,
        own_slots: 5,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::I32,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &RATION_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "createfood:cloth_sack",
        width: 176.0,
        height: 166.0,
        own_slots: 4,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::BlockPos,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &CLOTH_SLOTS,
        buttons: &[],
    },
    Spec {
        id: "createfood:cloth_sack_item",
        width: 176.0,
        height: 166.0,
        own_slots: 4,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::I32,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &CLOTH_SLOTS,
        buttons: &[],
    },
    // Titanium generic dynamic container
    Spec {
        id: "titanium:addon_container",
        width: 176.0,
        height: 166.0,
        own_slots: 0,
        dynamic_own: true,
        data_slots: 16,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::TitaniumLocator,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &[],
        buttons: &[],
    },
    // KubeJS programmable GUI
    Spec {
        id: "kubejs:menu",
        width: 176.0,
        height: 166.0,
        own_slots: 0,
        dynamic_own: false,
        data_slots: 0,
        order: PlayerOrder::OwnThenMainHotbar,
        extra: ExtraCodec::KubeJs,
        player_x: 8.0,
        main_y: 84.0,
        hotbar_y: 142.0,
        own_coords: &[],
        buttons: &[],
    },
];

pub(super) fn find_spec(id: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.id == id)
}

#[derive(Clone, Debug)]
pub(super) struct State {
    spec: &'static Spec,
    width: f32,
    height: f32,
    own_slots: usize,
    dynamic_has_player: bool,
    player_x: f32,
    main_y: f32,
    hotbar_y: f32,
    own_positions: Vec<(f32, f32)>,
    data: Vec<i32>,
    target_pos: Option<[i32; 3]>,
    target_entity: Option<i32>,
    slot_arg: Option<i32>,
    kube_inv_w: usize,
    kube_inv_h: usize,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let spec = find_spec(id)?;
        Some(Self::decode(spec, extra))
    }

    pub(super) fn decode(spec: &'static Spec, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut width = spec.width;
        let mut height = spec.height;
        let mut own_slots = spec.own_slots;
        let mut dynamic_has_player = spec.order != PlayerOrder::None;
        let mut player_x = spec.player_x;
        let mut main_y = spec.main_y;
        let mut hotbar_y = spec.hotbar_y;
        let mut own_positions = Vec::new();
        let mut target_pos = None;
        let mut target_entity = None;
        let mut slot_arg = None;
        let mut kube_inv_w = 0;
        let mut kube_inv_h = 0;

        match spec.extra {
            ExtraCodec::Empty => {
                // Ignore any optional trailing bytes if vanilla/Forge didn't expect extra data,
                // except keep strict empty or accept standard empty buffer.
            }
            ExtraCodec::BlockPos => {
                if !extra.is_empty() {
                    let [x, y, z] = unpack_block_pos(r.i64()?);
                    target_pos = Some([x, y, z]);
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing BlockPos extra menu data"));
                    }
                }
            }
            ExtraCodec::OptionalBlockPos => {
                if !extra.is_empty() {
                    if extra.len() == 8 {
                        let [x, y, z] = unpack_block_pos(r.i64()?);
                        target_pos = Some([x, y, z]);
                    } else {
                        return Err(Error::new("invalid BlockPos extra menu data"));
                    }
                }
            }
            ExtraCodec::I32 => {
                slot_arg = Some(r.i32()?);
                if r.remaining() != 0 {
                    return Err(Error::new("trailing i32 extra menu data"));
                }
            }
            ExtraCodec::BlockPosDirection => {
                let [x, y, z] = unpack_block_pos(r.i64()?);
                target_pos = Some([x, y, z]);
                let _dir = r.varint()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing BlockPos+Direction extra menu data"));
                }
            }
            ExtraCodec::PipezExtract => {
                let [x, y, z] = unpack_block_pos(r.i64()?);
                target_pos = Some([x, y, z]);
                let _dir = r.varint()?;
                slot_arg = Some(r.i32()?);
                if r.remaining() != 0 {
                    return Err(Error::new("trailing Pipez extract menu data"));
                }
            }
            ExtraCodec::TitaniumLocator => {
                let kind = r.string(64)?;
                match kind.as_str() {
                    "empty" => {}
                    "held_stack" => {
                        let _main_hand = r.bool()?;
                    }
                    "inventory_slot" => {
                        slot_arg = Some(r.i32()?);
                        let _finder = r.string(32767)?;
                    }
                    "tile_entity" => {
                        let [x, y, z] = unpack_block_pos(r.i64()?);
                        target_pos = Some([x, y, z]);
                    }
                    other => {
                        return Err(Error::new(format!("unknown Titanium locator {other}")));
                    }
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing Titanium locator data"));
                }
            }
            ExtraCodec::AutocannonAmmo => {
                let is_creative = r.bool()?;
                let _tracer_spacing = r.varint()?;
                let is_be = r.bool()?;
                if is_be {
                    let [x, y, z] = unpack_block_pos(r.i64()?);
                    target_pos = Some([x, y, z]);
                } else {
                    horizon_protocol::item::decode_slot_767(&mut r)?;
                }
                player_x = if is_creative { 18.0 } else { 8.0 };
                if r.remaining() != 0 {
                    return Err(Error::new("trailing autocannon ammo data"));
                }
            }
            ExtraCodec::OccultismSatchel => {
                slot_arg = Some(r.varint()?);
                let _uuid = r.uuid()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing satchel data"));
                }
            }
            ExtraCodec::MoonlightTarget => {
                if !extra.is_empty() {
                    if r.bool()? {
                        let [x, y, z] = unpack_block_pos(r.i64()?);
                        target_pos = Some([x, y, z]);
                    } else {
                        target_entity = Some(r.varint()?);
                    }
                    if r.remaining() != 0 {
                        return Err(Error::new("trailing Moonlight target data"));
                    }
                }
            }
            ExtraCodec::KubeJs => {
                width = f32::from(r.i16()?.max(16));
                height = f32::from(r.i16()?.max(16));
                let _label_x = r.i16()?;
                let _label_y = r.i16()?;
                let inventory_size = usize::from(r.u8()?);
                let w = usize::from(r.u8()?);
                let h = usize::from(r.u8()?);
                let px = i32::from(r.i16()?);
                let py = i32::from(r.i16()?);
                if r.remaining() != 0 {
                    return Err(Error::new("trailing KubeJS menu data"));
                }
                kube_inv_w = w;
                kube_inv_h = h;
                dynamic_has_player = inventory_size > 0 && px >= 0 && py >= 0;
                if dynamic_has_player {
                    let y_off = (h as i32 - 4) * 18;
                    player_x = px as f32;
                    main_y = (py + y_off) as f32;
                    hotbar_y = (py + 58 + y_off) as f32;
                }
                if inventory_size > 0 {
                    own_slots = w * h;
                    if own_slots > inventory_size {
                        return Err(Error::new("KubeJS menu grid exceeds its inventory"));
                    }
                    for row in 0..h {
                        for col in 0..w {
                            own_positions.push((
                                (89_i32 - 9 * w as i32 + col as i32 * 18) as f32,
                                (18 + row * 18) as f32,
                            ));
                        }
                    }
                }
            }
        }

        Ok(Self {
            spec,
            width,
            height,
            own_slots,
            dynamic_has_player,
            player_x,
            main_y,
            hotbar_y,
            own_positions,
            data: vec![0; spec.data_slots],
            target_pos,
            target_entity,
            slot_arg,
            kube_inv_w,
            kube_inv_h,
        })
    }

    pub(super) fn id(&self) -> &'static str {
        self.spec.id
    }

    pub(super) fn own_slots(&self) -> usize {
        self.own_slots
    }

    pub(super) fn slot_count(&self) -> usize {
        self.own_slots
    }

    pub(super) fn hides_player_inventory(&self) -> bool {
        !self.dynamic_has_player
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        if !self.spec.dynamic_own {
            return None;
        }
        let player = if self.dynamic_has_player { 36 } else { 0 };
        let own = count.checked_sub(player)?;
        self.own_slots = own;
        Some(own)
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        let player = if self.dynamic_has_player { 36 } else { 0 };
        self.own_slots + player
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        if !self.dynamic_has_player {
            return (wire < self.own_slots).then_some(own_slot_id(wire));
        }
        match self.spec.order {
            PlayerOrder::None => None,
            PlayerOrder::OwnThenMainHotbar => {
                if wire < self.own_slots {
                    Some(own_slot_id(wire))
                } else {
                    let p = wire - self.own_slots;
                    match p {
                        0..27 => Some(9 + p),
                        27..36 => Some(p - 27),
                        _ => None,
                    }
                }
            }
            PlayerOrder::MainHotbarThenOwn => {
                if wire < 27 {
                    Some(9 + wire)
                } else if wire < 36 {
                    Some(wire - 27)
                } else {
                    let o = wire - 36;
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            }
            PlayerOrder::HotbarMainThenOwn => {
                if wire < 9 {
                    Some(wire)
                } else if wire < 36 {
                    Some(wire)
                } else {
                    let o = wire - 36;
                    (o < self.own_slots).then_some(own_slot_id(o))
                }
            }
            PlayerOrder::SplitOwnMainHotbar { before, after } => {
                if wire < before {
                    Some(own_slot_id(wire))
                } else if wire < before + 27 {
                    Some(9 + (wire - before))
                } else if wire < before + 36 {
                    Some(wire - (before + 27))
                } else {
                    let tail = wire - (before + 36);
                    (tail < after).then_some(own_slot_id(before + tail))
                }
            }
        }
    }

    pub(super) fn outgoing_slot(&self, internal: usize) -> Option<usize> {
        (0..self.wire_slot_count()).find(|&w| self.incoming_slot(w) == Some(internal))
    }

    pub(super) fn set_data(&mut self, index: usize, value: i32) {
        if index >= self.data.len() && index < 64 {
            self.data.resize(index + 1, 0);
        }
        if let Some(slot) = self.data.get_mut(index) {
            *slot = value;
        }
    }

    pub(super) fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if (0..36).contains(&slot) && self.dynamic_has_player {
            return match slot {
                0..=8 => Some((self.player_x + slot as f32 * 18.0, self.hotbar_y)),
                9..=35 => {
                    let idx = slot - 9;
                    Some((
                        self.player_x + (idx % 9) as f32 * 18.0,
                        self.main_y + (idx / 9) as f32 * 18.0,
                    ))
                }
                _ => None,
            };
        }
        let own = own_slot_index(slot)?;
        if own >= self.own_slots {
            return None;
        }
        if let Some(pos) = self.own_positions.get(own) {
            return Some(*pos);
        }
        if let Some(rect) = self.spec.own_coords.get(own) {
            return Some((f32::from(rect.x), f32::from(rect.y)));
        }
        Some((
            8.0 + (own % 9) as f32 * 18.0,
            18.0 + (own / 9) as f32 * 18.0,
        ))
    }

    pub(super) fn button_rect(&self, index: usize) -> [f32; 4] {
        [self.width - 78.0, 22.0 + index as f32 * 16.0, 70.0, 14.0]
    }

    pub(super) fn click_button(&self, point: (f32, f32), button: u8) -> Option<i32> {
        if button != 0 {
            return None;
        }
        self.spec
            .buttons
            .iter()
            .enumerate()
            .find(|(idx, _)| contains(self.button_rect(*idx), point))
            .map(|(_, (id, _))| *id)
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut nodes = Vec::new();
        for (idx, (id, label)) in self.spec.buttons.iter().enumerate() {
            let [x, y, w, h] = self.button_rect(idx);
            nodes.push(Node {
                id: format!("{}-btn-{id}", self.spec.id),
                kind: Kind::Button,
                label: Some((*label).to_owned()),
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
        _translate: impl Fn(&str, &str) -> String,
    ) {
        recessed_panel(batch, atlas, [ox, oy, self.width, self.height], 0xffc6c6c6);
        let heading = if title.is_empty() {
            self.spec.id
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        let point = (cursor.0 - ox, cursor.1 - oy);
        for (idx, (_, label)) in self.spec.buttons.iter().enumerate() {
            let rect @ [x, y, w, h] = self.button_rect(idx);
            let fill = if contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], fill);
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
        if !self.data.is_empty() {
            let summary = format!("data[0]={}", self.data[0]);
            batch.text(
                atlas,
                &summary,
                ox + 8.0,
                oy + self.height - 12.0,
                0xff606060,
                false,
            );
        }
        let _ = (
            &self.target_pos,
            &self.target_entity,
            &self.slot_arg,
            self.kube_inv_w,
            self.kube_inv_h,
        );
    }
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    Some(tests::extra_for(find_spec(id)?.extra))
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::{Writer, pack_block_pos};

    pub(super) fn extra_for(codec: ExtraCodec) -> Vec<u8> {
        let mut w = Writer::new();
        match codec {
            ExtraCodec::Empty | ExtraCodec::OptionalBlockPos => {}
            ExtraCodec::BlockPos => w.i64(pack_block_pos([10, 64, -5])),
            ExtraCodec::I32 => w.i32(2),
            ExtraCodec::BlockPosDirection => {
                w.i64(pack_block_pos([1, 2, 3]));
                w.varint(1);
            }
            ExtraCodec::PipezExtract => {
                w.i64(pack_block_pos([1, 2, 3]));
                w.varint(0);
                w.i32(1);
            }
            ExtraCodec::TitaniumLocator => {
                w.string("tile_entity");
                w.i64(pack_block_pos([4, 70, 8]));
            }
            ExtraCodec::AutocannonAmmo => {
                w.bool(false);
                w.varint(4);
                w.bool(true);
                w.i64(pack_block_pos([0, 60, 0]));
            }
            ExtraCodec::OccultismSatchel => {
                w.varint(3);
                w.uuid(0x11223344);
            }
            ExtraCodec::MoonlightTarget => {
                w.bool(true);
                w.i64(pack_block_pos([7, 80, 9]));
            }
            ExtraCodec::KubeJs => {
                w.i16(176);
                w.i16(166);
                w.i16(8);
                w.i16(6);
                w.u8(27);
                w.u8(9);
                w.u8(3);
                w.i16(8);
                w.i16(102);
            }
        }
        w.data
    }

    #[test]
    fn opens_all_standard_menus_and_checks_special_layouts() {
        assert_eq!(SPECS.len(), 19);
        for spec in SPECS {
            let extra = extra_for(spec.extra);
            let mut st = State::open(spec.id, &extra).unwrap().unwrap();
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert_eq!(st.outgoing_slot(internal), Some(wire));
                    assert!(st.slot_position(internal).is_some());
                }
            }
            st.set_data(0, 77);
            if !spec.buttons.is_empty() {
                let rect = st.button_rect(0);
                assert_eq!(
                    st.click_button((rect[0] + 2.0, rect[1] + 2.0), 0),
                    Some(spec.buttons[0].0)
                );
                assert!(!st.nodes((0.0, 0.0)).is_empty());
            }
        }

        // aether:book_of_lore exact slot geometry
        let lore = State::open("aether:book_of_lore", &[]).unwrap().unwrap();
        assert_eq!(lore.slot_position(300), Some((83.0, 63.0)));
        assert_eq!(lore.slot_position(9), Some((48.0, 113.0)));
        assert_eq!(lore.slot_position(0), Some((48.0, 171.0)));

        // mowziesmobs:umvuthi_trade dynamic 1/0 sync (Empty extra codec)
        let mut umv = State::open("mowziesmobs:umvuthi_trade", &[])
            .unwrap()
            .unwrap();
        assert_eq!(umv.sync_contents_count(36), Some(0));
        assert_eq!(umv.own_slots(), 0);
        assert_eq!(umv.sync_contents_count(37), Some(1));
        assert_eq!(umv.own_slots(), 1);
        assert_eq!(umv.slot_position(300), Some((69.0, 54.0)));

        let extra = extra_for(ExtraCodec::KubeJs);
        let kube = State::open("kubejs:menu", &extra).unwrap().unwrap();
        assert_eq!(kube.wire_slot_count(), 63);
        assert_eq!(kube.slot_position(300), Some((8.0, 18.0)));
        assert_eq!(kube.slot_position(9), Some((8.0, 84.0)));
        assert!(State::open("kubejs:menu", &extra[..14]).unwrap().is_err());
        assert!(
            State::open("kubejs:menu", &[extra, vec![0]].concat())
                .unwrap()
                .is_err()
        );

        // Truncated/trailing checks
        assert!(
            State::open("createfood:ration_box", &[1, 2, 3])
                .unwrap()
                .is_err()
        );
        assert!(
            State::open("titanium:addon_container", &[])
                .unwrap()
                .is_err()
        );
    }
}
