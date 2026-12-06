//! Table-driven support for modded container menus with standard slot layouts,
//! `DataSlot`s, `ContainerButtonClick`, and simple `OpenScreen` extra data.

use super::{
    ae2_machines::{contains, recessed_panel},
    equipment_menus::{own_slot_id, own_slot_index},
    magic_tech_menus::Action,
};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
};
use horizon_world::nbt::Tag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExtraCodec {
    /// Empty or ignored extra data.
    Empty,
    /// Required BlockPos (i64), with any remaining factory bytes ignored.
    BlockPos,
    /// Optional 8-byte BlockPos (either 0 or 8 bytes) or arbitrary ignored bytes.
    OptionalBlockPos,
    /// Required inventory index (i32), with any remaining factory bytes ignored.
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

const AETHER_LIT_PROGRESS: &str = "aether:gui/sprites/menu/lit_progress";
const AETHER_BURN_PROGRESS: &str = "aether:gui/sprites/menu/burn_progress";
const AETHER_INCUBATION_PROGRESS: &str = "aether:gui/sprites/menu/incubation_progress";

struct AetherProgressLayer {
    sprite: &'static str,
    rect: [i32; 4],
    full_size: [i32; 2],
    fallback: u32,
}

impl AetherProgressLayer {
    fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas, (ox, oy): (f32, f32)) {
        let [x, y, w, h] = self.rect.map(|value| value as f32);
        if let Some(mut uv) = atlas.sprites.get(self.sprite).copied() {
            let [full_w, full_h] = self.full_size.map(|value| value as f32);
            uv.u1 = uv.u0 + (uv.u1 - uv.u0) * (w / full_w);
            uv.v0 = uv.v1 - (uv.v1 - uv.v0) * (h / full_h);
            batch.rect_uv(ox + x, oy + y, w, h, uv, u32::MAX);
        } else {
            batch.fill(atlas, ox + x, oy + y, w, h, self.fallback);
        }
    }
}

fn draw_menu_sheet(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    [x, y, w, h]: [i32; 4],
    sprite: &str,
    [u, v]: [i32; 2],
    sheet: f32,
) -> bool {
    let Some(mut uv) = atlas.sprites.get(sprite).copied() else {
        return false;
    };
    let du = (uv.u1 - uv.u0) / sheet;
    let dv = (uv.v1 - uv.v0) / sheet;
    let (w, h) = (w as f32, h as f32);
    uv.u0 += u as f32 * du;
    uv.v0 += v as f32 * dv;
    uv.u1 = uv.u0 + w * du;
    uv.v1 = uv.v0 + h * dv;
    batch.rect_uv(ox + x as f32, oy + y as f32, w, h, uv, u32::MAX);
    true
}

fn scale_aether_progress(value: i32, total: i32, pixels: i32) -> i32 {
    if total > 0 {
        (value.saturating_mul(pixels) / total).max(0)
    } else {
        0
    }
}

const FURNACE_SLOTS: [SlotRect; 3] = [s(56, 17), s(56, 53), s(116, 35)];
const INCUBATOR_SLOTS: [SlotRect; 2] = [s(73, 17), s(73, 53)];
const COMBINER_SLOTS: [SlotRect; 4] = [s(57, 17), s(80, 17), s(103, 17), s(80, 53)];
const ANVIL3_SLOTS: [SlotRect; 3] = [s(27, 47), s(76, 47), s(134, 47)];
const OSSUARY_SLOTS: [SlotRect; 2] = [s(20, 33), s(143, 33)];
const OSSUARY_COLUMNS: usize = 4;
const OSSUARY_ROWS: usize = 3;
const OSSUARY_VISIBLE_RECIPES: usize = OSSUARY_COLUMNS * OSSUARY_ROWS;
const SCULPTOR_BEGIN_RECT: [f32; 4] = [115.0, 52.0, 56.0, 20.0];
const ELEPHANT_CHEST_SLOTS: usize = 25;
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
    while i < ELEPHANT_CHEST_SLOTS {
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
        buttons: &[],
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
        height: 168.0,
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
        height: 168.0,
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
        height: 168.0,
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
        height: 168.0,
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

#[derive(Clone, Copy, Debug)]
enum TitaniumKind {
    Inventory,
    Tank,
    Filter(usize),
}

#[derive(Clone, Debug)]
struct TitaniumControl {
    label: String,
    button: i32,
    data: Tag,
}

fn titanium_field<'a>(tag: &'a Tag, path: &str) -> Option<&'a Tag> {
    path.split('.').try_fold(tag, |tag, field| tag.get(field))
}

// Provider field names and component names from pinned Industrial Foregoing constructors.
fn titanium_components(provider: &str) -> &'static [(&'static str, &'static str, TitaniumKind)] {
    match provider {
        "industrialforegoing:animal_feeder" => &[("input", "food", TitaniumKind::Inventory)],
        "industrialforegoing:animal_rancher" => &[
            ("tank", "fluid_output", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:biofuel_generator" => &[("biofuel", "biofuel", TitaniumKind::Tank)],
        "industrialforegoing:bioreactor" => &[
            ("input.Inventory", "input", TitaniumKind::Inventory),
            ("water", "water", TitaniumKind::Tank),
            ("biofuel", "biofuel", TitaniumKind::Tank),
        ],
        "industrialforegoing:block_breaker" => &[("output", "output", TitaniumKind::Inventory)],
        "industrialforegoing:block_placer" => &[("input", "input", TitaniumKind::Inventory)],
        "industrialforegoing:dissolution_chamber" => &[
            ("input.Inventory", "input", TitaniumKind::Inventory),
            ("inputFluid", "input_fluid", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
            ("outputFluid", "output_fluid", TitaniumKind::Tank),
        ],
        "industrialforegoing:dye_mixer" => &[
            ("inputRed", "input_red", TitaniumKind::Inventory),
            ("inputGreen", "input_green", TitaniumKind::Inventory),
            ("inputBlue", "input_blue", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:enchantment_applicator" => &[
            ("tank", "essence", TitaniumKind::Tank),
            ("inputFirst", "inputFirst", TitaniumKind::Inventory),
            ("inputSecond", "inputSecond", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:enchantment_extractor" => &[
            (
                "inputEnchantedItem",
                "inputEnchantedItem",
                TitaniumKind::Inventory,
            ),
            ("inputBook", "inputBook", TitaniumKind::Inventory),
            (
                "outputNoEnchantedItem",
                "outputNoEnchantedItem",
                TitaniumKind::Inventory,
            ),
            (
                "outputEnchantedBook",
                "outputEnchantedBook",
                TitaniumKind::Inventory,
            ),
            ("tank", "essence", TitaniumKind::Tank),
        ],
        "industrialforegoing:enchantment_factory" => &[
            ("tank", "essence", TitaniumKind::Tank),
            ("inputFirst", "input", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:enchantment_sorter" => &[
            ("input", "input", TitaniumKind::Inventory),
            ("noEnchanted", "noEnchanted", TitaniumKind::Inventory),
            ("enchantedItems", "enchanted", TitaniumKind::Inventory),
        ],
        "industrialforegoing:fermentation_station" => &[
            ("input", "input", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Tank),
            ("catalyst", "catalyst", TitaniumKind::Tank),
        ],
        "industrialforegoing:fluid_collector" => &[("tank", "output", TitaniumKind::Tank)],
        "industrialforegoing:fluid_extractor" => &[("tank", "latex", TitaniumKind::Tank)],
        "industrialforegoing:fluid_laser_base" => &[
            ("catalyst", "lens", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Tank),
        ],
        "industrialforegoing:fluid_placer" => &[("tank", "input", TitaniumKind::Tank)],
        "industrialforegoing:fluid_sieving_machine" => &[
            ("input", "input", TitaniumKind::Tank),
            ("sand", "sand", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:hydroponic_bed" => &[
            ("water", "water", TitaniumKind::Tank),
            ("ether", "ether", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
            ("simulation_slot", "simulation", TitaniumKind::Inventory),
        ],
        "industrialforegoing:infinity_charger" => {
            &[("chargingSlot", "charging", TitaniumKind::Inventory)]
        }
        "industrialforegoing:latex_processing_unit" => &[
            ("latex", "latex", TitaniumKind::Tank),
            ("water", "water", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:marine_fisher" => &[("output", "output", TitaniumKind::Inventory)],
        "industrialforegoing:material_stonework_factory" => &[
            ("water", "water", TitaniumKind::Tank),
            ("lava", "lava", TitaniumKind::Tank),
            (
                "inventoryGenerator",
                "inventoryGenerator",
                TitaniumKind::Inventory,
            ),
            ("inventoryFirst", "inventoryFirst", TitaniumKind::Inventory),
            (
                "inventorySecond",
                "inventorySecond",
                TitaniumKind::Inventory,
            ),
            ("inventoryThird", "inventoryThird", TitaniumKind::Inventory),
            ("inventoryFourth", "inventoryFour", TitaniumKind::Inventory),
        ],
        "industrialforegoing:mechanical_dirt" => &[("meat", "meat", TitaniumKind::Tank)],
        "industrialforegoing:mob_crusher" => &[
            ("tank", "essence", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:mob_duplicator" => &[
            ("tank", "essence", TitaniumKind::Tank),
            ("input", "mob_imprisonment_tool", TitaniumKind::Inventory),
        ],
        "industrialforegoing:ore_laser_base" => &[
            ("lens", "lens", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:pitiful_generator" => {
            &[("fuel", "fuel_input", TitaniumKind::Inventory)]
        }
        "industrialforegoing:plant_fertilizer" => {
            &[("fertilizer", "fertilizer", TitaniumKind::Inventory)]
        }
        "industrialforegoing:plant_gatherer" => &[
            ("output", "output", TitaniumKind::Inventory),
            ("tank", "sludge", TitaniumKind::Tank),
            ("ether", "ether", TitaniumKind::Tank),
        ],
        "industrialforegoing:plant_sower" => &[
            ("input.Inventory", "input", TitaniumKind::Inventory),
            ("filter", "filter", TitaniumKind::Filter(9)),
        ],
        "industrialforegoing:potion_brewer" => &[
            (
                "brewingItems.Inventory",
                "brewingInput",
                TitaniumKind::Inventory,
            ),
            ("filter", "filter", TitaniumKind::Filter(1)),
            ("water", "water", TitaniumKind::Tank),
            ("blazeInput", "blazeInput", TitaniumKind::Inventory),
            ("bottleInput", "bottleInput", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:resourceful_furnace" => &[
            ("input", "input", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
            ("tank", "essence", TitaniumKind::Tank),
        ],
        "industrialforegoing:sewage_composter" => &[
            ("sewage", "sewage", TitaniumKind::Tank),
            ("fertilizerOutput", "fertilizer", TitaniumKind::Inventory),
        ],
        "industrialforegoing:sewer" => &[
            ("sewage", "sewage", TitaniumKind::Tank),
            ("essence", "essence", TitaniumKind::Tank),
        ],
        "industrialforegoing:simulated_hydroponic_bed" => &[
            ("output", "output", TitaniumKind::Inventory),
            ("simulation_slot", "simulation", TitaniumKind::Inventory),
            ("seed", "seed", TitaniumKind::Inventory),
        ],
        "industrialforegoing:mob_slaughter_factory" => &[
            ("meat", "meat", TitaniumKind::Tank),
            ("pinkSlime", "pink_slime", TitaniumKind::Tank),
        ],
        "industrialforegoing:sludge_refiner" => &[
            ("sludge", "sludge", TitaniumKind::Tank),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:spores_recreator" => &[
            ("tank", "water", TitaniumKind::Tank),
            ("input", "input", TitaniumKind::Inventory),
            ("output", "output", TitaniumKind::Inventory),
        ],
        "industrialforegoing:washing_factory" => &[
            ("input", "input", TitaniumKind::Inventory),
            ("meatInput", "meat", TitaniumKind::Tank),
            ("meatOutput", "output", TitaniumKind::Tank),
        ],
        "industrialforegoing:water_condensator" => &[("water", "water", TitaniumKind::Tank)],
        "industrialforegoing:wither_builder" => &[
            ("top", "wither_skulls", TitaniumKind::Inventory),
            ("middle", "soulsand", TitaniumKind::Inventory),
        ],
        _ => &[],
    }
}

// Grid geometry and insertion order from provider constructors, MachineTile and TankInteractionBundle.
fn titanium_layout(provider: &str) -> &'static [(i16, i16, usize, usize)] {
    match provider {
        "industrialforegoing:animal_feeder" => &[(180, 11, 4, 1), (53, 22, 18, 6)],
        "industrialforegoing:animal_rancher" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (74, 22, 15, 5),
        ],
        "industrialforegoing:bioreactor" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (69, 22, 9, 3),
        ],
        "industrialforegoing:block_breaker" => &[(180, 11, 4, 1), (54, 22, 18, 6)],
        "industrialforegoing:block_placer" => &[(180, 11, 4, 1), (54, 22, 18, 6)],
        "industrialforegoing:dye_mixer" => &[
            (180, 11, 4, 1),
            (33, 21, 1, 1),
            (33, 40, 1, 1),
            (33, 59, 1, 1),
            (134, 58, 1, 1),
        ],
        "industrialforegoing:enchantment_applicator" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (60, 40, 1, 1),
            (85, 40, 1, 1),
            (145, 40, 1, 1),
        ],
        "industrialforegoing:enchantment_extractor" => &[
            (180, 11, 4, 1),
            (40, 22, 1, 1),
            (40, 58, 1, 1),
            (90, 22, 3, 3),
            (90, 58, 3, 3),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
        ],
        "industrialforegoing:enchantment_factory" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (70, 54, 1, 1),
            (135, 54, 1, 1),
        ],
        "industrialforegoing:enchantment_sorter" => &[
            (180, 11, 4, 1),
            (35, 40, 1, 1),
            (90, 20, 4, 4),
            (90, 60, 4, 4),
        ],
        "industrialforegoing:fermentation_station" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:fluid_collector" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:fluid_extractor" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:fluid_laser_base" => &[
            (180, 11, 4, 1),
            (50, 42, 1, 2),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
        ],
        "industrialforegoing:fluid_placer" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:fluid_sieving_machine" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (60, 31, 4, 2),
            (140, 40, 1, 1),
        ],
        "industrialforegoing:hydroponic_bed" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (79, 22, 15, 5),
            (106, 80, 1, 1),
        ],
        "industrialforegoing:infinity_charger" => &[(180, 11, 4, 1), (80, 40, 1, 1)],
        "industrialforegoing:latex_processing_unit" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (104, 22, 9, 3),
        ],
        "industrialforegoing:marine_fisher" => &[(180, 11, 4, 1), (50, 22, 18, 6)],
        "industrialforegoing:mechanical_dirt" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:mob_crusher" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (64, 22, 18, 6),
        ],
        "industrialforegoing:mob_duplicator" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (64, 22, 1, 1),
        ],
        "industrialforegoing:ore_laser_base" => &[(180, 11, 4, 1), (30, 24, 6, 2), (74, 24, 15, 5)],
        "industrialforegoing:plant_fertilizer" => &[(180, 11, 4, 1), (50, 22, 18, 6)],
        "industrialforegoing:plant_gatherer" => &[
            (180, 11, 4, 1),
            (78, 22, 15, 5),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
        ],
        "industrialforegoing:plant_sower" => &[(180, 11, 4, 1), (108, 22, 9, 3)],
        "industrialforegoing:potion_brewer" => &[
            (180, 11, 4, 1),
            (55, 19, 6, 6),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (45, 61, 1, 1),
            (123, 42, 1, 1),
            (82, 64, 3, 3),
        ],
        "industrialforegoing:resourceful_furnace" => &[
            (180, 11, 4, 1),
            (44, 22, 3, 1),
            (110, 22, 3, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
        ],
        "industrialforegoing:sewage_composter" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (90, 22, 12, 4),
        ],
        "industrialforegoing:sewer" => &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)],
        "industrialforegoing:simulated_hydroponic_bed" => &[
            (180, 11, 4, 1),
            (45, 22, 21, 7),
            (106, 80, 1, 1),
            (79, 80, 1, 1),
        ],
        "industrialforegoing:mob_slaughter_factory" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:sludge_refiner" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (80, 22, 15, 5),
        ],
        "industrialforegoing:spores_recreator" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (53, 22, 3, 1),
            (110, 22, 9, 3),
        ],
        "industrialforegoing:washing_factory" => &[
            (180, 11, 4, 1),
            (40, 40, 1, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
        ],
        "industrialforegoing:water_condensator" => {
            &[(180, 11, 4, 1), (180, 101, 1, 1), (180, 154, 1, 1)]
        }
        "industrialforegoing:animal_baby_separator" => &[(180, 11, 4, 1)],
        "industrialforegoing:laser_drill" => &[(180, 11, 4, 1)],
        "industrialforegoing:mob_detector" => &[(180, 11, 4, 1)],
        "industrialforegoing:stasis_chamber" => &[(180, 11, 4, 1)],
        "industrialforegoing:pitiful_generator" => &[(46, 22, 1, 1)],
        "industrialforegoing:material_stonework_factory" => &[
            (180, 11, 4, 1),
            (180, 101, 1, 1),
            (180, 154, 1, 1),
            (74, 23, 2, 1),
            (94, 23, 2, 1),
            (114, 23, 2, 1),
            (134, 23, 2, 1),
            (154, 23, 2, 1),
        ],
        "industrialforegoing:wither_builder" => &[
            (180, 11, 4, 1),
            (64, 25, 3, 3),
            (64, 43, 3, 3),
            (82, 61, 1, 1),
        ],
        _ => &[],
    }
}

// Shared button IDs are assigned by MultiButtonComponent in superclass constructor order.
fn titanium_buttons(provider: &str) -> &'static [(i32, &'static str)] {
    match provider {
        "industrialforegoing:infinity_drill"
        | "industrialforegoing:infinity_saw"
        | "industrialforegoing:infinity_hammer"
        | "industrialforegoing:infinity_trident"
        | "industrialforegoing:infinity_launcher"
        | "industrialforegoing:infinity_nuke" => &[
            (1, "Previous tier"),
            (2, "Next tier"),
            (3, "Toggle charging"),
            (-10, "Toggle special mode"),
        ],
        "industrialforegoing:animal_baby_separator" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
            (3, "Move adults/babies"),
        ],
        "industrialforegoing:animal_feeder" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:animal_rancher" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:bioreactor" => {
            &[(0, "Cycle redstone mode"), (1, "Lock/unlock inputs")]
        }
        "industrialforegoing:block_breaker" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:block_placer" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:dissolution_chamber" => {
            &[(0, "Cycle redstone mode"), (1, "Lock/unlock inputs")]
        }
        "industrialforegoing:dye_mixer" => &[
            (0, "Cycle redstone mode"),
            (1, "Previous dye"),
            (2, "Next dye"),
        ],
        "industrialforegoing:enchantment_applicator" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:enchantment_extractor" => &[
            (0, "Cycle redstone mode"),
            (1, "Extract/consume enchantments"),
        ],
        "industrialforegoing:enchantment_factory" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:enchantment_sorter" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:fermentation_station" => &[
            (0, "Cycle redstone mode"),
            (1, "Cycle seal"),
            (2, "Cycle production"),
        ],
        "industrialforegoing:fluid_collector" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:fluid_extractor" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:fluid_laser_base" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:fluid_placer" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:fluid_sieving_machine" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:hydroponic_bed" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:infinity_charger" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:laser_drill" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:latex_processing_unit" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:marine_fisher" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:material_stonework_factory" => &[
            (0, "Cycle redstone mode"),
            (1, "Next generator recipe"),
            (2, "Next first operation"),
            (3, "Next second operation"),
            (4, "Next third operation"),
            (5, "Next fourth operation"),
        ],
        "industrialforegoing:mechanical_dirt" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:mob_crusher" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
            (3, "Produce/consume experience"),
        ],
        "industrialforegoing:mob_detector" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:mob_duplicator" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:ore_laser_base" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:plant_fertilizer" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:plant_gatherer" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:plant_sower" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
            (3, "Lock/unlock inputs"),
        ],
        "industrialforegoing:potion_brewer" => &[
            (0, "Cycle redstone mode"),
            (1, "Lock/unlock brewing inputs"),
        ],
        "industrialforegoing:resourceful_furnace" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:sewage_composter" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:sewer" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:simulated_hydroponic_bed" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:mob_slaughter_factory" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:sludge_refiner" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:spores_recreator" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:stasis_chamber" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        "industrialforegoing:washing_factory" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:water_condensator" => &[(0, "Cycle redstone mode")],
        "industrialforegoing:wither_builder" => &[
            (0, "Cycle redstone mode"),
            (1, "Show/hide work area"),
            (2, "Show/hide particles"),
        ],
        _ => &[],
    }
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
    sculptor_can_begin: bool,
    ossuary_recipe_count: usize,
    ossuary_scroll: f32,
    elephant_chested: Option<bool>,
    kube_inv_w: usize,
    kube_inv_h: usize,
    titanium_locator: Vec<u8>,
    titanium_fields: Option<Tag>,
    titanium_provider: String,
    titanium_page: usize,
    titanium_editing: bool,
    titanium_filter_text: String,
}

impl State {
    pub(super) fn titanium_host_slot(&self, selected: usize) -> Option<usize> {
        if self.spec.extra != ExtraCodec::TitaniumLocator {
            return None;
        }
        let mut r = Reader::new(&self.titanium_locator);
        match r.string(64).ok()?.as_str() {
            "held_stack" => Some(if r.bool().ok()? { selected } else { 504 }),
            "inventory_slot" => {
                let slot = r.i32().ok()?;
                if r.string(32767).ok()? != "main_inventory" {
                    return None;
                }
                match slot {
                    0..=35 => Some(slot as usize),
                    36..=39 => Some(500 + (slot - 36) as usize),
                    40 => Some(504),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    pub(super) fn context_target(&self) -> Option<[i32; 3]> {
        self.target_pos
    }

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
                target_pos = Some(unpack_block_pos(r.i64()?));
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
            sculptor_can_begin: false,
            ossuary_recipe_count: 0,
            ossuary_scroll: 0.0,
            elephant_chested: None,
            kube_inv_w,
            kube_inv_h,
            titanium_locator: if spec.extra == ExtraCodec::TitaniumLocator {
                extra.to_vec()
            } else {
                Vec::new()
            },
            titanium_fields: None,
            titanium_provider: String::new(),
            titanium_page: 0,
            titanium_editing: false,
            titanium_filter_text: String::new(),
        })
    }

    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        if self.spec.extra != ExtraCodec::TitaniumLocator || channel != "titanium:tile_field" {
            return Ok(false);
        }
        let mut r = Reader::new(bytes);
        let pos = unpack_block_pos(r.i64()?);
        let tag = r.nbt()?;
        if r.remaining() != 0 {
            return Err(Error::new("trailing Titanium tile field data"));
        }
        if self.target_pos != Some(pos) {
            return Ok(false);
        }
        self.set_titanium_tag(&tag);
        Ok(true)
    }

    pub(super) fn set_titanium_tag(&mut self, tag: &Tag) {
        if self.spec.extra != ExtraCodec::TitaniumLocator {
            return;
        }
        let Tag::Compound(update) = tag else {
            return;
        };
        let fields = self
            .titanium_fields
            .get_or_insert_with(|| Tag::Compound(Default::default()));
        if let Tag::Compound(fields) = fields {
            fields.extend(update.clone());
        }
        self.width = 416.0;
        self.height = 240.0;
    }

    pub(super) fn set_titanium_provider(&mut self, provider: &str) {
        if self.spec.extra != ExtraCodec::TitaniumLocator || self.titanium_provider == provider {
            return;
        }
        self.titanium_provider = provider.to_owned();
        self.titanium_page = 0;
        self.width = 416.0;
        self.height = 240.0;
        self.main_y = 102.0;
        self.hotbar_y = 160.0;
        self.own_positions.clear();
        for &(x, y, count, columns) in titanium_layout(provider) {
            self.own_positions.extend((0..count).map(|slot| {
                (
                    f32::from(x) + (slot % columns) as f32 * 18.0,
                    f32::from(y) + (slot / columns) as f32 * 18.0,
                )
            }));
        }
        // MachineTile augments are the first four component slots.
        if matches!(
            provider,
            "industrialforegoing:dissolution_chamber"
                | "industrialforegoing:resourceful_furnace"
                | "industrialforegoing:latex_processing_unit"
        ) {
            self.own_positions.clear();
            self.own_positions
                .extend((0..4).map(|i| (180.0, 11.0 + i as f32 * 18.0)));
            match provider {
                "industrialforegoing:dissolution_chamber" => {
                    self.own_positions.extend([
                        (34.0, 19.0),
                        (56.0, 17.0),
                        (78.0, 19.0),
                        (32.0, 41.0),
                        (80.0, 41.0),
                        (34.0, 63.0),
                        (56.0, 65.0),
                        (78.0, 63.0),
                    ]);
                    self.own_positions.extend([(180.0, 101.0), (180.0, 154.0)]);
                    self.own_positions
                        .extend((0..3).map(|i| (129.0, 22.0 + i as f32 * 18.0)));
                }
                "industrialforegoing:resourceful_furnace" => {
                    self.own_positions
                        .extend((0..3).map(|i| (44.0, 22.0 + i as f32 * 18.0)));
                    self.own_positions
                        .extend((0..3).map(|i| (110.0, 22.0 + i as f32 * 18.0)));
                    self.own_positions.extend([(180.0, 101.0), (180.0, 154.0)]);
                }
                _ => {
                    self.own_positions.extend([(180.0, 101.0), (180.0, 154.0)]);
                    self.own_positions
                        .extend((0..9).map(|i| {
                            (104.0 + (i % 3) as f32 * 18.0, 22.0 + (i / 3) as f32 * 18.0)
                        }));
                }
            }
        }
    }

    pub(super) fn focused(&self) -> bool {
        self.titanium_editing
    }

    pub(super) fn push_text(&mut self, text: &str) -> Action {
        if !self.titanium_editing {
            return Action::Ignored;
        }
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            if self.titanium_filter_text.len() + ch.len_utf8() > 8192 {
                break;
            }
            self.titanium_filter_text.push(ch);
        }
        Action::Consumed
    }

    pub(super) fn backspace(&mut self) -> Action {
        if !self.titanium_editing {
            return Action::Ignored;
        }
        self.titanium_filter_text.pop();
        Action::Consumed
    }

    fn titanium_controls(&self) -> Vec<TitaniumControl> {
        let mut controls = Vec::new();
        for &(button, label) in titanium_buttons(&self.titanium_provider) {
            controls.push(TitaniumControl {
                label: label.into(),
                button,
                data: Tag::Compound(Default::default()),
            });
        }
        let Some(fields) = &self.titanium_fields else {
            return controls;
        };
        for &(field, name, kind) in titanium_components(&self.titanium_provider) {
            let Some(value) = titanium_field(fields, field) else {
                continue;
            };
            if let Some(modes) = value.get("FacingModes") {
                for side in ["FRONT", "BACK", "LEFT", "RIGHT", "TOP", "BOTTOM"] {
                    let Some(Tag::String(mode)) = modes.get(side) else {
                        continue;
                    };
                    let mode = mode.to_string_lossy();
                    let Some(current) = ["NONE", "ENABLED", "PUSH", "PULL"]
                        .iter()
                        .position(|candidate| *candidate == mode)
                    else {
                        continue;
                    };
                    controls.push(TitaniumControl {
                        label: format!("{name} {side}: {mode}"),
                        button: -1,
                        data: Tag::compound([
                            ("Name", Tag::String(name.into())),
                            ("Facing", Tag::String(side.into())),
                            ("Next", Tag::Int(((current + 1) % 4) as i32)),
                        ]),
                    });
                }
            }
            if matches!(kind, TitaniumKind::Tank) {
                for fill in [true, false] {
                    controls.push(TitaniumControl {
                        label: format!("{} {name}", if fill { "Fill tank" } else { "Drain tank" }),
                        button: -3,
                        data: Tag::compound([
                            ("Name", Tag::String(name.into())),
                            ("Fill", Tag::Byte(i8::from(fill))),
                        ]),
                    });
                }
            }
            if let TitaniumKind::Filter(slots) = kind {
                for slot in 0..slots {
                    controls.push(TitaniumControl {
                        label: format!("Set {name} filter {}", slot + 1),
                        button: -2,
                        data: Tag::compound([
                            ("Name", Tag::String(name.into())),
                            ("Slot", Tag::Int(slot as i32)),
                        ]),
                    });
                }
            }
        }
        controls
    }

    pub(super) fn click_action(&mut self, point: (f32, f32), button: u8) -> Action {
        match self.id() {
            "mowziesmobs:sculptor_trade" if button == 0 && contains(SCULPTOR_BEGIN_RECT, point) => {
                if let Some(entity) = self.target_entity.filter(|_| self.sculptor_can_begin) {
                    let mut writer = Writer::new();
                    writer.i32(entity);
                    return Action::Send("mowziesmobs:message_sculptor_trade", writer.data);
                }
                return Action::Ignored;
            }
            "graveyard:ossuary_screen_handler" => {
                let Some(id) = self.click_button(point, button) else {
                    return Action::Ignored;
                };
                // The screen calls clickMenuButton locally before sending the packet.
                // Invalid indexes within the visible grid still send but leave selection alone.
                if (id as usize) < self.ossuary_recipe_count {
                    self.set_data(0, id);
                }
                return Action::Button(id);
            }
            _ => {}
        }
        if self.spec.extra != ExtraCodec::TitaniumLocator {
            return Action::Ignored;
        }
        if button > 1 {
            return Action::Ignored;
        }
        self.titanium_editing = contains([218.0, 18.0, 188.0, 18.0], point);
        if self.titanium_editing {
            return Action::Consumed;
        }
        let controls = self.titanium_controls();
        if contains([218.0, 198.0, 90.0, 16.0], point) {
            self.titanium_page = self.titanium_page.saturating_sub(1);
            return Action::Consumed;
        }
        if contains([316.0, 198.0, 90.0, 16.0], point) {
            self.titanium_page = (self.titanium_page + 1).min(controls.len().saturating_sub(1) / 8);
            return Action::Consumed;
        }
        for (row, control) in controls
            .iter()
            .skip(self.titanium_page * 8)
            .take(8)
            .enumerate()
        {
            if !contains([218.0, 42.0 + row as f32 * 19.0, 188.0, 17.0], point) {
                continue;
            }
            let mut tag = control.data.clone();
            if control.button >= 0 {
                if let Tag::Compound(fields) = &mut tag {
                    fields.insert("Button".into(), Tag::Int(i32::from(button)));
                }
            }
            if control.button == -1 && button == 1 {
                if let Tag::Compound(fields) = &mut tag {
                    if let Some(Tag::Int(next)) =
                        fields.get_mut(&horizon_world::nbt::JavaString::from("Next"))
                    {
                        *next = (*next + 2) % 4;
                    }
                }
            }
            if control.button == -2 {
                let text = self.titanium_filter_text.trim();
                let filter = if text.is_empty() {
                    Tag::Compound(Default::default())
                } else if text.starts_with('{') {
                    let Ok((value @ Tag::Compound(_), used)) = horizon_world::nbt::parse_snbt(text)
                    else {
                        return Action::Consumed;
                    };
                    if used != text.len() {
                        return Action::Consumed;
                    }
                    value
                } else {
                    if !text.contains(':') || text.chars().any(char::is_whitespace) {
                        return Action::Consumed;
                    }
                    Tag::compound([("id", Tag::String(text.into())), ("count", Tag::Int(1))])
                };
                if let Tag::Compound(fields) = &mut tag {
                    fields.insert("Filter".into(), filter);
                }
            }
            let mut w = Writer::new();
            w.bytes(&self.titanium_locator);
            w.varint(control.button);
            w.nbt(&tag);
            return Action::Send("titanium:button_click", w.data);
        }
        Action::Ignored
    }

    pub(super) fn status(&self) -> serde_json::Value {
        let mut status = serde_json::json!({"id":self.id(),"data":self.data,"target":self.target_pos,"locator_bytes":self.titanium_locator.len(),"provider":self.titanium_provider,"addon_controls":self.titanium_controls().len(),"fields":self.titanium_fields.as_ref().map(horizon_client::scoreboard::tag_to_json)});
        if let Some(pos) = self.aether_incubator_position() {
            status["incubator_pos"] = serde_json::json!(pos);
        }
        status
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

    fn aether_progress_layers(&self) -> [Option<AetherProgressLayer>; 2] {
        let (flame_x, fuel_pixels, default_fuel_duration) = match self.id() {
            "aether:altar" | "aether:freezer" => (57, 13, 200),
            "aether:incubator" => (74, 11, 1000),
            _ => return [None, None],
        };
        let [fuel_left, fuel_duration, elapsed, duration, ..] = self.data[..] else {
            return [None, None];
        };
        let flame = (fuel_left > 0).then(|| {
            let fuel_duration = if fuel_duration == 0 {
                default_fuel_duration
            } else {
                fuel_duration
            };
            let height = scale_aether_progress(fuel_left, fuel_duration, fuel_pixels).min(13) + 1;
            AetherProgressLayer {
                sprite: AETHER_LIT_PROGRESS,
                rect: [flame_x, 49 - height, 14, height],
                full_size: [14, 14],
                fallback: 0xffd99c3a,
            }
        });
        let process = if self.id() == "aether:incubator" {
            // IncubatorScreen crops the vertical progress sprite from the bottom.
            let height = scale_aether_progress(elapsed, duration, 54).min(54);
            (height > 0).then_some(AetherProgressLayer {
                sprite: AETHER_INCUBATION_PROGRESS,
                rect: [103, 70 - height, 10, height],
                full_size: [10, 54],
                fallback: 0xffd9c16d,
            })
        } else {
            // AbstractAetherFurnaceScreen always draws at least the first column.
            let width = scale_aether_progress(elapsed, duration, 24).min(23) + 1;
            Some(AetherProgressLayer {
                sprite: AETHER_BURN_PROGRESS,
                rect: [79, 34, width, 16],
                full_size: [24, 16],
                fallback: 0xffd9c16d,
            })
        };
        [flame, process]
    }

    fn aether_incubator_position(&self) -> Option<[i32; 3]> {
        if self.id() != "aether:incubator" {
            return None;
        }
        let [_, _, _, _, x, y, z, ..] = self.data[..] else {
            return None;
        };
        Some([x, y, z])
    }

    pub(super) fn set_sculptor_context(
        &mut self,
        entity: Option<i32>,
        satisfies_desire: bool,
        obstructed: bool,
    ) {
        if self.id() == "mowziesmobs:sculptor_trade" {
            self.target_entity = entity;
            self.sculptor_can_begin = entity.is_some() && satisfies_desire && !obstructed;
        }
    }

    pub(super) fn set_ossuary_recipes(&mut self, count: usize, input_changed: bool) {
        if self.id() == "graveyard:ossuary_screen_handler" {
            self.ossuary_recipe_count = count;
            if input_changed {
                self.set_data(0, -1);
            }
            if count == 0 {
                self.ossuary_scroll = 0.0;
            }
        }
    }

    fn ossuary_offset(&self) -> usize {
        let rows = self.ossuary_recipe_count.div_ceil(OSSUARY_COLUMNS);
        let max_scroll = rows.saturating_sub(OSSUARY_ROWS);
        (self.ossuary_scroll * max_scroll as f32).round() as usize * OSSUARY_COLUMNS
    }

    fn ossuary_recipe_rect(index: usize) -> [f32; 4] {
        [
            52.0 + (index % OSSUARY_COLUMNS) as f32 * 16.0,
            14.0 + (index / OSSUARY_COLUMNS) as f32 * 18.0,
            16.0,
            18.0,
        ]
    }

    pub(super) fn wheel(&mut self, delta: f32) -> bool {
        if self.id() != "graveyard:ossuary_screen_handler" {
            return false;
        }
        let rows = self.ossuary_recipe_count.div_ceil(OSSUARY_COLUMNS);
        if rows > OSSUARY_ROWS {
            self.ossuary_scroll =
                (self.ossuary_scroll - delta / (rows - OSSUARY_ROWS) as f32).clamp(0.0, 1.0);
        }
        true
    }

    pub(super) fn bind_elephant(&mut self, entity: i32, chested: bool) {
        if self.id() == "naturalist:elephant" {
            self.target_entity = Some(entity);
            self.elephant_chested = Some(chested);
        }
    }

    pub(super) fn sync_elephant_chested(&mut self, entity: i32, chested: bool) {
        if self.id() == "naturalist:elephant" && self.target_entity == Some(entity) {
            self.elephant_chested = Some(chested);
        }
    }

    pub(super) fn slot_active(&self, slot: usize) -> bool {
        self.elephant_chested != Some(false)
            || own_slot_index(slot).is_none_or(|index| index >= ELEPHANT_CHEST_SLOTS)
    }

    fn combiner_progress_rect(&self) -> Option<[i32; 4]> {
        if self.id() != "deep_aether:combiner_menu" {
            return None;
        }
        // CombinerMenu: DataSlot 0 is elapsed time, 1 is total time.
        let [elapsed, duration, ..] = self.data[..] else {
            return None;
        };
        if elapsed <= 0 || duration == 0 {
            return None;
        }
        let height = elapsed.wrapping_mul(14).wrapping_div(duration);
        (height > 0).then_some([63, 36, 51, height])
    }

    fn weapon_fusion_error_rect(&self, [base, addition, result]: [bool; 3]) -> Option<[i32; 4]> {
        (self.id() == "cataclysm:weapon_fusion" && (base || addition) && !result)
            .then_some([99, 45, 28, 21])
    }

    pub(super) fn draw_weapon_fusion_error(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin: (f32, f32),
        occupied: [bool; 3],
    ) {
        if let Some(rect @ [x, y, _, _]) = self.weapon_fusion_error_rect(occupied)
            && !draw_menu_sheet(
                batch, atlas, origin, rect, "cataclysm:gui/fusion", [176, 0], 256.0,
            )
        {
            batch.text(
                atlas, "×", origin.0 + x as f32 + 9.0, origin.1 + y as f32 + 6.0,
                0xff902020, false,
            );
        }
    }

    pub(super) fn button_rect(&self, index: usize) -> [f32; 4] {
        [self.width - 78.0, 22.0 + index as f32 * 16.0, 70.0, 14.0]
    }

    pub(super) fn click_button(&self, point: (f32, f32), button: u8) -> Option<i32> {
        if self.id() == "graveyard:ossuary_screen_handler" {
            // OssuaryScreen forwards clicks over any of the twelve cells when canCraft.
            if self.ossuary_recipe_count == 0 {
                return None;
            }
            let cell = (0..OSSUARY_VISIBLE_RECIPES)
                .find(|&cell| contains(Self::ossuary_recipe_rect(cell), point))?;
            return self.ossuary_offset().checked_add(cell)?.try_into().ok();
        }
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
        if self.spec.extra == ExtraCodec::TitaniumLocator {
            nodes.push(Node {
                id: "titanium-filter-input".into(),
                kind: Kind::Button,
                label: Some(format!(
                    "Filter item or saved-stack SNBT: {}",
                    self.titanium_filter_text
                )),
                rect: [ox + 218.0, oy + 18.0, 188.0, 18.0],
                enabled: true,
            });
            let controls = self.titanium_controls();
            for (row, control) in controls
                .iter()
                .skip(self.titanium_page * 8)
                .take(8)
                .enumerate()
            {
                nodes.push(Node {
                    id: format!("titanium-addon-{}", self.titanium_page * 8 + row),
                    kind: Kind::Button,
                    label: Some(control.label.clone()),
                    rect: [ox + 218.0, oy + 42.0 + row as f32 * 19.0, 188.0, 17.0],
                    enabled: true,
                });
            }
            for (id, label, x, enabled) in [
                ("previous", "Previous", 218.0, self.titanium_page > 0),
                (
                    "next",
                    "Next",
                    316.0,
                    (self.titanium_page + 1) * 8 < controls.len(),
                ),
            ] {
                nodes.push(Node {
                    id: format!("titanium-{id}"),
                    kind: Kind::Button,
                    label: Some(label.into()),
                    rect: [ox + x, oy + 198.0, 90.0, 16.0],
                    enabled,
                });
            }
        }
        if self.id() == "mowziesmobs:sculptor_trade" {
            let [x, y, w, h] = SCULPTOR_BEGIN_RECT;
            nodes.push(Node {
                id: "mowziesmobs:sculptor_trade-begin".into(),
                kind: Kind::Button,
                label: Some("Begin".into()),
                rect: [ox + x, oy + y, w, h],
                enabled: self.sculptor_can_begin,
            });
        }
        if self.id() == "graveyard:ossuary_screen_handler" {
            let offset = self.ossuary_offset();
            for cell in 0..OSSUARY_VISIBLE_RECIPES.min(self.ossuary_recipe_count.saturating_sub(offset)) {
                let [x, y, w, h] = Self::ossuary_recipe_rect(cell);
                let id = offset + cell;
                nodes.push(Node {
                    id: format!("graveyard:ossuary_screen_handler-btn-{id}"),
                    kind: Kind::Button,
                    label: Some((id + 1).to_string()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: true,
                });
            }
        }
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
        translate: impl Fn(&str, &str) -> String,
        background_drawn: bool,
    ) {
        if !background_drawn {
            recessed_panel(batch, atlas, [ox, oy, self.width, self.height], 0xffc6c6c6);
        }
        for layer in self.aether_progress_layers().iter().flatten() {
            layer.draw(batch, atlas, (ox, oy));
        }
        if let Some(rect @ [x, y, w, h]) = self.combiner_progress_rect()
            && !draw_menu_sheet(
                batch, atlas, (ox, oy), rect, "deep_aether:gui/combiner_gui", [176, 0], 256.0,
            )
        {
            batch.fill(atlas, ox + x as f32, oy + y as f32, w as f32, h as f32, 0xffd9c16d);
        }
        if self.elephant_chested == Some(true) {
            draw_menu_sheet(
                batch,
                atlas,
                (ox, oy),
                [79, 17, 90, 90],
                "naturalist:gui/container/elephant",
                [176, 17],
                288.0,
            );
        }
        let trade_heading;
        let heading: &str = if self.id() == "mowziesmobs:umvuthana_trade" {
            trade_heading = translate("entity.mowziesmobs.umvuthana.trade", "Trade");
            &trade_heading
        } else if title.is_empty() {
            self.spec.id
        } else {
            title
        };
        let (label_x, label_y) = match self.id() {
            "cataclysm:weapon_fusion" => (66.0, 18.0),
            "graveyard:ossuary_screen_handler" => (8.0, 5.0),
            "mowziesmobs:sculptor_trade" => {
                ((self.width - HudBatch::text_width(atlas, heading)) / 2.0 + 30.0, 6.0)
            }
            "mowziesmobs:umvuthana_trade" => {
                ((self.width - HudBatch::text_width(atlas, heading)) / 2.0 + 26.0, 6.0)
            }
            _ => (8.0, 6.0),
        };
        batch.text(atlas, heading, ox + label_x, oy + label_y, 0xff404040, false);
        let point = (cursor.0 - ox, cursor.1 - oy);
        if self.id() == "mowziesmobs:sculptor_trade" {
            let [x, y, w, h] = SCULPTOR_BEGIN_RECT;
            let fill = if self.sculptor_can_begin && contains(SCULPTOR_BEGIN_RECT, point) {
                0xffeeeeee
            } else if self.sculptor_can_begin {
                0xffaaaaaa
            } else {
                0xff999999
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], fill);
            let label = translate("entity.mowziesmobs.sculptor.trade.button.text", "Begin");
            let label_x = ox + x + (w - HudBatch::text_width(atlas, &label)) / 2.0;
            batch.text(atlas, &label, label_x, oy + y + 6.0, 0xff202020, false);
        }
        if self.id() == "graveyard:ossuary_screen_handler" {
            let offset = self.ossuary_offset();
            for cell in 0..OSSUARY_VISIBLE_RECIPES.min(self.ossuary_recipe_count.saturating_sub(offset)) {
                let rect @ [x, y, w, h] = Self::ossuary_recipe_rect(cell);
                let id = offset + cell;
                let fill = if self.data[0] == id as i32 {
                    0xffd8b77f
                } else if contains(rect, point) {
                    0xffeeeeee
                } else {
                    0xffaaaaaa
                };
                recessed_panel(batch, atlas, [ox + x, oy + y + 1.0, w, h], fill);
                batch.text(atlas, &(id + 1).to_string(), ox + x + 2.0, oy + y + 6.0, 0xff202020, false);
            }
        }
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
        if self.spec.extra == ExtraCodec::TitaniumLocator {
            for node in self.nodes((ox, oy)) {
                let [x, y, w, h] = node.rect;
                recessed_panel(
                    batch,
                    atlas,
                    [x, y, w, h],
                    if node.enabled { 0xffaaaaaa } else { 0xff999999 },
                );
                if let Some(label) = node.label {
                    let label: String = label.chars().take(30).collect();
                    batch.text(atlas, &label, x + 3.0, y + 4.0, 0xff202020, false);
                }
            }
            let text: String = self.titanium_provider.chars().take(32).collect();
            batch.text(atlas, &text, ox + 218.0, oy + 223.0, 0xff404040, false);
        } else if let Some(Tag::Compound(fields)) = &self.titanium_fields {
            for (row, (name, value)) in fields.iter().take(11).enumerate() {
                let value = horizon_client::scoreboard::tag_to_json(value);
                let text = format!("{}: {value}", name.to_string_lossy());
                let text: String = text.chars().take(27).collect();
                batch.text(
                    atlas,
                    &text,
                    ox + self.spec.width + 4.0,
                    oy + 18.0 + row as f32 * 12.0,
                    0xff404040,
                    false,
                );
            }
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

    #[test]
    fn titanium_held_and_inventory_hosts_resolve_without_guessing_foreign_finders() {
        let mut w = Writer::new();
        w.string("held_stack");
        w.bool(false);
        let mut state = State::open("titanium:addon_container", &w.data)
            .unwrap()
            .unwrap();
        assert_eq!(state.titanium_host_slot(4), Some(504));
        state.set_titanium_provider("industrialforegoing:infinity_drill");
        assert_eq!(
            state
                .titanium_controls()
                .iter()
                .map(|c| c.button)
                .collect::<Vec<_>>(),
            [1, 2, 3, -10]
        );
        let rect = [220.0, 44.0 + 19.0 * 3.0];
        let Action::Send(channel, bytes) = state.click_action((rect[0], rect[1]), 0) else {
            panic!("expected inherited infinity control");
        };
        assert_eq!(channel, "titanium:button_click");
        let mut r = Reader::new(&bytes[w.data.len()..]);
        assert_eq!(r.varint().unwrap(), -10);
        let mut w = Writer::new();
        w.string("inventory_slot");
        w.i32(12);
        w.string("main_inventory");
        let state = State::open("titanium:addon_container", &w.data)
            .unwrap()
            .unwrap();
        assert_eq!(state.titanium_host_slot(4), Some(12));
        let mut w = Writer::new();
        w.string("inventory_slot");
        w.i32(12);
        w.string("unknown:finder");
        assert_eq!(
            State::open("titanium:addon_container", &w.data)
                .unwrap()
                .unwrap()
                .titanium_host_slot(4),
            None
        );
    }

    fn click_titanium_control(
        state: &mut State,
        label: &str,
        mouse: u8,
    ) -> (&'static str, Vec<u8>) {
        let controls = state.titanium_controls();
        let index = controls
            .iter()
            .position(|control| control.label == label)
            .unwrap();
        state.titanium_page = index / 8;
        let Action::Send(channel, bytes) =
            state.click_action((220.0, 44.0 + (index % 8) as f32 * 19.0), mouse)
        else {
            panic!("expected source-defined Titanium action");
        };
        (channel, bytes)
    }

    #[test]
    fn titanium_provider_names_geometry_and_reserved_actions_follow_source() {
        let extra = extra_for(ExtraCodec::TitaniumLocator);
        let mut state = State::open("titanium:addon_container", &extra)
            .unwrap()
            .unwrap();
        state.set_titanium_provider("industrialforegoing:resourceful_furnace");
        state.sync_contents_count(48);
        assert_eq!(state.slot_position(300), Some((180.0, 11.0)));
        assert_eq!(state.slot_position(304), Some((44.0, 22.0)));
        assert_eq!(state.slot_position(309), Some((110.0, 58.0)));
        assert_eq!(state.slot_position(310), Some((180.0, 101.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 102.0)));
        state.set_titanium_tag(&Tag::compound([(
            "tank",
            Tag::compound([(
                "FacingModes",
                Tag::compound([("FRONT", Tag::String("ENABLED".into()))]),
            )]),
        )]));
        let (channel, bytes) = click_titanium_control(&mut state, "essence FRONT: ENABLED", 1);
        assert_eq!(channel, "titanium:button_click");
        assert!(bytes.starts_with(&extra));
        let mut r = Reader::new(&bytes[extra.len()..]);
        assert_eq!(r.varint().unwrap(), -1);
        let tag = r.nbt().unwrap();
        assert_eq!(tag.get("Name"), Some(&Tag::String("essence".into())));
        assert_eq!(tag.get("Facing"), Some(&Tag::String("FRONT".into())));
        assert_eq!(tag.get("Next"), Some(&Tag::Int(0)));
        assert_eq!(r.remaining(), 0);
        let (_, bytes) = click_titanium_control(&mut state, "Fill tank essence", 0);
        let mut r = Reader::new(&bytes[extra.len()..]);
        assert_eq!(r.varint().unwrap(), -3);
        assert_eq!(r.nbt().unwrap().get("Fill"), Some(&Tag::Byte(1)));
        state.set_titanium_provider("unknown:machine");
        assert!(state.titanium_controls().is_empty());
    }

    #[test]
    fn titanium_ghost_filters_send_selected_slot_and_saved_stack_metadata() {
        let extra = extra_for(ExtraCodec::TitaniumLocator);
        let mut state = State::open("titanium:addon_container", &extra)
            .unwrap()
            .unwrap();
        state.set_titanium_provider("industrialforegoing:plant_sower");
        state.set_titanium_tag(&Tag::compound([(
            "filter",
            Tag::Compound(Default::default()),
        )]));
        state.titanium_filter_text="{id:\"minecraft:wheat_seeds\",count:1,components:{\"minecraft:custom_data\":{seed:1b}}}".into();
        let (_, bytes) = click_titanium_control(&mut state, "Set filter filter 9", 0);
        let mut r = Reader::new(&bytes[extra.len()..]);
        assert_eq!(r.varint().unwrap(), -2);
        let tag = r.nbt().unwrap();
        assert_eq!(tag.get("Slot"), Some(&Tag::Int(8)));
        assert_eq!(
            tag.get("Filter").unwrap().get("id"),
            Some(&Tag::String("minecraft:wheat_seeds".into()))
        );
        assert_eq!(
            tag.get("Filter")
                .unwrap()
                .get("components")
                .unwrap()
                .get("minecraft:custom_data")
                .unwrap()
                .get("seed"),
            Some(&Tag::Byte(1))
        );
        assert_eq!(r.remaining(), 0);
        state.titanium_filter_text = "{invalid".into();
        state.titanium_page = 0;
        let index = state
            .titanium_controls()
            .iter()
            .position(|c| c.label == "Set filter filter 1")
            .unwrap();
        state.titanium_page = index / 8;
        assert!(matches!(
            state.click_action((220.0, 44.0 + (index % 8) as f32 * 19.0), 0),
            Action::Consumed
        ));
    }

    #[test]
    fn titanium_field_sync_is_targeted_atomic_and_retains_incremental_fields() {
        let mut state = State::open(
            "titanium:addon_container",
            &extra_for(ExtraCodec::TitaniumLocator),
        )
        .unwrap()
        .unwrap();
        let mut w = Writer::new();
        w.i64(pack_block_pos([4, 70, 8]));
        w.nbt(&Tag::compound([("energy", Tag::Int(400))]));
        assert!(state.payload("titanium:tile_field", &w.data).unwrap());
        let mut other = Writer::new();
        other.i64(pack_block_pos([4, 70, 9]));
        other.nbt(&Tag::compound([("energy", Tag::Int(0))]));
        assert!(!state.payload("titanium:tile_field", &other.data).unwrap());
        let mut trailing = w.data.clone();
        trailing.push(0);
        assert!(state.payload("titanium:tile_field", &trailing).is_err());
        assert_eq!(
            state.titanium_fields.as_ref().unwrap().get("energy"),
            Some(&Tag::Int(400))
        );
        let mut update = Writer::new();
        update.i64(pack_block_pos([4, 70, 8]));
        update.nbt(&Tag::compound([("progress", Tag::Int(20))]));
        state.payload("titanium:tile_field", &update.data).unwrap();
        assert_eq!(
            state.titanium_fields.as_ref().unwrap().get("energy"),
            Some(&Tag::Int(400))
        );
        assert_eq!(
            state.titanium_fields.as_ref().unwrap().get("progress"),
            Some(&Tag::Int(20))
        );
    }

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
            if spec.id == "graveyard:ossuary_screen_handler" {
                st.set_ossuary_recipes(4, false);
                assert_eq!(st.click_button((54.0, 16.0), 0), Some(0));
                assert!(!st.nodes((0.0, 0.0)).is_empty());
            }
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

    #[test]
    fn supplementaries_safe_uses_the_vanilla_shulker_box_layout() {
        // SafeContainerMenu extends net.minecraft.world.inventory.ShulkerBoxMenu (crn in the
        // 1.21.1 client jar): 27 slots at (8 + c * 18, 18 + r * 18), then main rows at
        // 84 + r * 18 and the hotbar at y 142.
        let safe = State::open(
            "supplementaries:safe",
            &extra_for(ExtraCodec::MoonlightTarget),
        )
        .unwrap()
        .unwrap();
        assert_eq!(safe.size(), (176.0, 166.0));
        assert_eq!(safe.wire_slot_count(), 63);
        assert_eq!(safe.incoming_slot(0), Some(300));
        assert_eq!(safe.slot_position(300), Some((8.0, 18.0)));
        assert_eq!(safe.incoming_slot(26), Some(326));
        assert_eq!(safe.slot_position(326), Some((152.0, 54.0)));
        assert_eq!(safe.incoming_slot(27), Some(9));
        assert_eq!(safe.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(safe.incoming_slot(53), Some(35));
        assert_eq!(safe.slot_position(35), Some((152.0, 120.0)));
        assert_eq!(safe.incoming_slot(54), Some(0));
        assert_eq!(safe.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(safe.incoming_slot(63), None);
        assert_eq!(safe.outgoing_slot(326), Some(26));
        // SafeContainerMenu(int, Inventory, FriendlyByteBuf) reads one TileOrEntityTarget.
        assert_eq!(safe.context_target(), Some([7, 80, 9]));
        let mut entity = Writer::new();
        entity.bool(false);
        entity.varint(12);
        let by_entity = State::open("supplementaries:safe", &entity.data)
            .unwrap()
            .unwrap();
        assert_eq!(by_entity.target_entity, Some(12));
        assert_eq!(by_entity.context_target(), None);
        entity.u8(0);
        assert!(
            State::open("supplementaries:safe", &entity.data)
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn supplementaries_pulley_ignores_its_buffer_and_maps_the_single_rope_slot() {
        // PulleyContainerMenu(int, Inventory, FriendlyByteBuf) ignores the buffer and adds
        // one slot at (79, 39), then main rows at 84 + r * 18 and the hotbar at y 142.
        for extra in [Vec::new(), vec![1_u8, 2, 3]] {
            let pulley = State::open("supplementaries:pulley_block", &extra)
                .unwrap()
                .unwrap();
            assert_eq!(pulley.context_target(), None);
            assert_eq!(pulley.wire_slot_count(), 37);
            assert_eq!(pulley.incoming_slot(0), Some(300));
            assert_eq!(pulley.slot_position(300), Some((79.0, 39.0)));
            assert_eq!(pulley.slot_position(301), None);
            assert_eq!(pulley.incoming_slot(1), Some(9));
            assert_eq!(pulley.slot_position(9), Some((8.0, 84.0)));
            assert_eq!(pulley.incoming_slot(28), Some(0));
            assert_eq!(pulley.slot_position(0), Some((8.0, 142.0)));
            assert_eq!(pulley.incoming_slot(36), Some(8));
            assert_eq!(pulley.slot_position(8), Some((152.0, 142.0)));
            assert_eq!(pulley.incoming_slot(37), None);
            assert_eq!(pulley.outgoing_slot(300), Some(0));
        }
    }

    fn assert_aether_layout(state: &State, machine_slots: &[(f32, f32)]) {
        assert_eq!(state.size(), (176.0, 166.0));
        assert_eq!(state.own_slots(), machine_slots.len());
        assert_eq!(state.context_target(), None);
        assert_eq!(state.target_entity, None);
        assert_eq!(state.slot_arg, None);
        let expected = machine_slots
            .iter()
            .copied()
            .enumerate()
            .map(|(i, position)| (300 + i, position))
            .chain((0..27).map(|i| {
                (9 + i, (8.0 + (i % 9) as f32 * 18.0, 84.0 + (i / 9) as f32 * 18.0))
            }))
            .chain((0..9).map(|i| (i, (8.0 + i as f32 * 18.0, 142.0))));
        for (wire, (slot, position)) in expected.enumerate() {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.outgoing_slot(slot), Some(wire));
            assert_eq!(state.slot_position(slot), Some(position));
        }
        assert_eq!(state.wire_slot_count(), machine_slots.len() + 36);
        assert_eq!(state.incoming_slot(machine_slots.len() + 36), None);
    }

    fn aether_layer_rects(state: &State) -> [Option<[i32; 4]>; 2] {
        state.aether_progress_layers().map(|layer| layer.map(|layer| layer.rect))
    }

    #[test]
    fn aether_altar_maps_furnace_slots_and_scales_synced_progress() {
        // AltarMenu, AbstractAetherFurnaceMenu, AltarScreen, AbstractAetherFurnaceScreen.
        let mut altar = State::open("aether:altar", &[]).unwrap().unwrap();
        assert_aether_layout(&altar, &[(56.0, 17.0), (56.0, 53.0), (116.0, 35.0)]);
        assert_eq!(altar.data, [0; 4]);
        assert_eq!(aether_layer_rects(&altar), [None, Some([79, 34, 1, 16])]);
        for (index, value) in [45, 90, 75, 100].into_iter().enumerate() {
            altar.set_data(index, value);
        }
        assert_eq!(
            aether_layer_rects(&altar),
            [Some([57, 42, 14, 7]), Some([79, 34, 19, 16])]
        );
        assert_eq!(altar.click_button((21.0, 35.0), 0), None);
    }

    #[test]
    fn aether_freezer_keeps_fuel_and_recipe_progress_independent() {
        // FreezerMenu, AbstractAetherFurnaceMenu, FreezerScreen, AbstractAetherFurnaceScreen.
        let mut freezer = State::open("aether:freezer", &[]).unwrap().unwrap();
        assert_aether_layout(&freezer, &[(56.0, 17.0), (56.0, 53.0), (116.0, 35.0)]);
        assert_eq!(freezer.data, [0; 4]);
        freezer.set_data(0, 100);
        freezer.set_data(2, 25);
        assert_eq!(
            aether_layer_rects(&freezer),
            [Some([57, 42, 14, 7]), Some([79, 34, 1, 16])]
        );
        freezer.set_data(3, 100);
        freezer.set_data(0, 0);
        assert_eq!(aether_layer_rects(&freezer), [None, Some([79, 34, 7, 16])]);
        assert_eq!(freezer.click_button((21.0, 35.0), 0), None);
    }

    #[test]
    fn aether_incubator_uses_seven_data_slots_and_bottom_up_progress() {
        // IncubatorMenu, IncubatorBlockEntity$1, IncubatorScreen.
        let mut incubator = State::open("aether:incubator", &[]).unwrap().unwrap();
        assert_aether_layout(&incubator, &[(73.0, 17.0), (73.0, 53.0)]);
        assert_eq!(incubator.data, [0; 7]);
        assert_eq!(aether_layer_rects(&incubator), [None, None]);
        for (index, value) in [250, 0, 56, 112, -17, 64, 23].into_iter().enumerate() {
            incubator.set_data(index, value);
        }
        assert_eq!(
            aether_layer_rects(&incubator),
            [Some([74, 46, 14, 3]), Some([103, 43, 10, 27])]
        );
        assert_eq!(incubator.status()["incubator_pos"], serde_json::json!([-17, 64, 23]));
        incubator.set_data(1, 500);
        incubator.set_data(3, 0);
        assert_eq!(aether_layer_rects(&incubator), [Some([74, 43, 14, 6]), None]);
        incubator.set_data(0, 0);
        assert_eq!(aether_layer_rects(&incubator), [None, None]);
        assert_eq!(incubator.click_button((38.0, 35.0), 0), None);
    }

    fn assert_menu_k_layout(
        state: &State,
        size: (f32, f32),
        own: &[(f32, f32)],
        main_y: f32,
        hotbar_y: f32,
    ) {
        assert_eq!(state.size(), size);
        assert_eq!(state.own_slots(), own.len());
        assert_eq!(state.wire_slot_count(), own.len() + 36);
        let slots = own
            .iter()
            .copied()
            .enumerate()
            .map(|(i, position)| (300 + i, position))
            .chain((0..27).map(|i| {
                (9 + i, (8.0 + (i % 9) as f32 * 18.0, main_y + (i / 9) as f32 * 18.0))
            }))
            .chain((0..9).map(|i| (i, (8.0 + i as f32 * 18.0, hotbar_y))));
        for (wire, (slot, position)) in slots.enumerate() {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.outgoing_slot(slot), Some(wire));
            assert_eq!(state.slot_position(slot), Some(position));
        }
        assert_eq!(state.incoming_slot(own.len() + 36), None);
    }

    fn assert_createfood_factory(id: &str, extra: &[u8], own: &[(f32, f32)]) -> State {
        for length in 0..extra.len() {
            assert!(State::open(id, &extra[..length]).unwrap().is_err());
        }
        let mut framed = extra.to_vec();
        framed.extend_from_slice(&[0xa5, 0x5a]);
        let state = State::open(id, extra).unwrap().unwrap();
        let suffixed = State::open(id, &framed).unwrap().unwrap();
        // MenuRegistration reads only the argument from the NeoForge factory buffer.
        assert_eq!(state.context_target(), suffixed.context_target());
        assert_eq!(state.slot_arg, suffixed.slot_arg);
        assert_menu_k_layout(&state, (176.0, 168.0), own, 84.0, 142.0);
        assert!(state.data.is_empty());
        assert!(state.nodes((0.0, 0.0)).is_empty());
        assert_eq!(state.click_button((115.0, 52.0), 0), None);
        state
    }

    #[test]
    fn createfood_cloth_sack_block_uses_signed_position_and_four_storage_slots() {
        // MenuRegistration, NeoForge ClothSackBlockMenu, ClothSackBlockScreen.
        let state = assert_createfood_factory(
            "createfood:cloth_sack",
            &pack_block_pos([-38, -29, 12]).to_be_bytes(),
            &[(71.0, 25.0), (89.0, 25.0), (71.0, 43.0), (89.0, 43.0)],
        );
        assert_eq!(state.context_target(), Some([-38, -29, 12]));
        assert_eq!(state.slot_arg, None);
    }

    #[test]
    fn createfood_cloth_sack_item_reads_fixed_inventory_index_before_slot_sync() {
        // MenuRegistration, NeoForge ClothSackItemMenu, ClothSackItemScreen.
        let state = assert_createfood_factory(
            "createfood:cloth_sack_item",
            &[0, 0, 0, 18],
            &[(71.0, 25.0), (89.0, 25.0), (71.0, 43.0), (89.0, 43.0)],
        );
        assert_eq!(state.slot_arg, Some(18));
        assert_eq!(state.context_target(), None);
        assert_eq!(state.outgoing_slot(18), Some(13));
    }

    #[test]
    fn createfood_ration_box_block_places_its_five_storage_slots_left_to_right() {
        // MenuRegistration, NeoForge RationBoxBlockMenu, RationBoxBlockScreen.
        let state = assert_createfood_factory(
            "createfood:ration_box",
            &pack_block_pos([17, 67, -24]).to_be_bytes(),
            &[(44.0, 35.0), (62.0, 35.0), (80.0, 35.0), (98.0, 35.0), (116.0, 35.0)],
        );
        assert_eq!(state.context_target(), Some([17, 67, -24]));
        assert_eq!(state.slot_arg, None);
    }

    #[test]
    fn createfood_ration_box_item_preserves_the_hotbar_host_index() {
        // MenuRegistration, NeoForge RationBoxItemMenu, RationBoxItemScreen.
        let state = assert_createfood_factory(
            "createfood:ration_box_item",
            &[0, 0, 0, 8],
            &[(44.0, 35.0), (62.0, 35.0), (80.0, 35.0), (98.0, 35.0), (116.0, 35.0)],
        );
        assert_eq!(state.slot_arg, Some(8));
        assert_eq!(state.context_target(), None);
        assert_eq!(state.outgoing_slot(8), Some(40));
    }

    #[test]
    fn mowzies_sculptor_begin_uses_referenced_entity_and_requires_valid_payment() {
        // ContainerSculptorTrade, ContainerTradeBase, GuiSculptorTrade, MessageSculptorTrade.
        let mut state = State::open("mowziesmobs:sculptor_trade", &[]).unwrap().unwrap();
        assert_menu_k_layout(&state, (176.0, 166.0), &[(69.0, 54.0)], 84.0, 142.0);
        assert!(state.data.is_empty());
        assert_eq!(state.target_entity, None);
        assert_eq!(state.nodes((0.0, 0.0))[0].rect, [115.0, 52.0, 56.0, 20.0]);
        let point = (116.0, 53.0);
        for (entity, payment, obstructed) in [
            (None, true, false),
            (Some(0x10203), false, false),
            (Some(0x10203), true, true),
        ] {
            state.set_sculptor_context(entity, payment, obstructed);
            assert!(!state.nodes((0.0, 0.0))[0].enabled);
            assert!(matches!(state.click_action(point, 0), Action::Ignored));
        }
        state.set_sculptor_context(Some(0x10203), true, false);
        assert!(state.nodes((0.0, 0.0))[0].enabled);
        let Action::Send(channel, body) = state.click_action(point, 0) else {
            panic!("expected MessageSculptorTrade");
        };
        assert_eq!(channel, "mowziesmobs:message_sculptor_trade");
        assert_eq!(body, [0, 1, 2, 3]);
        assert!(matches!(state.click_action(point, 1), Action::Ignored));
        assert!(matches!(state.click_action((171.0, 53.0), 0), Action::Ignored));
        assert_eq!(state.click_button(point, 0), None);
    }

    #[test]
    fn mowzies_umvuthana_trade_has_input_then_result_and_no_trade_button() {
        // ContainerUmvuthanaTrade, ContainerTradeBase, GuiUmvuthanaTrade.
        let mut state = State::open("mowziesmobs:umvuthana_trade", &[]).unwrap().unwrap();
        assert_menu_k_layout(
            &state, (176.0, 166.0), &[(80.0, 54.0), (133.0, 54.0)], 84.0, 142.0,
        );
        assert!(state.data.is_empty());
        assert!(state.nodes((0.0, 0.0)).is_empty());
        for point in [(80.0, 54.0), (133.0, 54.0), (115.0, 52.0)] {
            assert!(matches!(state.click_action(point, 0), Action::Ignored));
            assert_eq!(state.click_button(point, 0), None);
        }
    }

    #[test]
    fn cataclysm_weapon_fusion_error_requires_an_input_and_no_result() {
        // WeaponfusionMenu, ItemCombinerMenu, GUIWeponfusion.
        let state = State::open("cataclysm:weapon_fusion", &[]).unwrap().unwrap();
        assert_menu_k_layout(
            &state, (176.0, 166.0), &[(27.0, 47.0), (76.0, 47.0), (134.0, 47.0)], 84.0, 142.0,
        );
        assert!(state.data.is_empty());
        assert_eq!(state.weapon_fusion_error_rect([false, false, false]), None);
        for occupied in [[true, false, false], [false, true, false], [true, true, false]] {
            assert_eq!(state.weapon_fusion_error_rect(occupied), Some([99, 45, 28, 21]));
        }
        assert_eq!(state.weapon_fusion_error_rect([true, true, true]), None);
        assert_eq!(state.click_button((105.0, 50.0), 0), None);
    }

    #[test]
    fn deep_aether_combiner_scales_elapsed_and_total_into_vertical_progress() {
        // CombinerMenu and CombinerScreen.renderProgressArrow.
        let mut state = State::open("deep_aether:combiner_menu", &[]).unwrap().unwrap();
        assert_menu_k_layout(
            &state,
            (176.0, 166.0),
            &[(57.0, 17.0), (80.0, 17.0), (103.0, 17.0), (80.0, 53.0)],
            84.0,
            142.0,
        );
        assert_eq!(state.data, [0, 0]);
        assert_eq!(state.combiner_progress_rect(), None);
        state.set_data(0, 73);
        assert_eq!(state.combiner_progress_rect(), None);
        state.set_data(1, 120);
        assert_eq!(state.combiner_progress_rect(), Some([63, 36, 51, 8]));
        state.set_data(0, 120);
        assert_eq!(state.combiner_progress_rect(), Some([63, 36, 51, 14]));
        state.set_data(0, 0);
        assert_eq!(state.combiner_progress_rect(), None);
        assert_eq!(state.click_button((20.0, 34.0), 0), None);
    }

    #[test]
    fn graveyard_ossuary_scrolls_recipe_ids_and_tracks_local_and_synced_selection() {
        // OssuaryScreenHandler.clickMenuButton and OssuaryScreen.mouseClicked.
        let mut state = State::open("graveyard:ossuary_screen_handler", &[]).unwrap().unwrap();
        assert_menu_k_layout(&state, (176.0, 166.0), &[(20.0, 33.0), (143.0, 33.0)], 84.0, 142.0);
        assert_eq!(state.data, [0]);
        let point = (53.0, 15.0);
        assert!(state.nodes((0.0, 0.0)).is_empty());
        assert!(matches!(state.click_action(point, 0), Action::Ignored));
        state.set_ossuary_recipes(17, true);
        assert_eq!(state.data, [-1]);
        let nodes = state.nodes((0.0, 0.0));
        assert_eq!(nodes.len(), 12);
        assert_eq!(nodes[11].rect, [100.0, 50.0, 16.0, 18.0]);
        assert!(matches!(state.click_action((101.0, 51.0), 0), Action::Button(11)));
        assert_eq!(state.data, [11]);
        assert!(state.wheel(-1.0));
        assert_eq!(state.click_button(point, 0), Some(4));
        assert!(state.wheel(-1.0));
        assert_eq!(state.click_button(point, 1), Some(8));
        assert!(matches!(state.click_action((53.0, 51.0), 0), Action::Button(16)));
        assert_eq!(state.data, [16]);
        // Padded grid cells still send a button id, but the handler leaves selection unchanged.
        assert!(matches!(state.click_action((69.0, 51.0), 0), Action::Button(17)));
        assert_eq!(state.data, [16]);
        state.set_data(0, 9);
        assert_eq!(state.data, [9]);
        state.set_ossuary_recipes(0, true);
        assert_eq!(state.data, [-1]);
        state.set_ossuary_recipes(3, true);
        assert_eq!(state.click_button(point, 0), Some(0));
        assert_eq!(state.click_button((116.0, 15.0), 0), None);
    }

    #[test]
    fn naturalist_elephant_chest_visibility_keeps_all_twenty_seven_wire_slots() {
        // ElephantInventoryMenu, ElephantInventoryMenu$ChestSlot, ElephantInventoryScreen.
        let mut state = State::open("naturalist:elephant", &[]).unwrap().unwrap();
        let slots: Vec<_> = (0..25)
            .map(|i| (80.0 + 18.0 * (i % 5) as f32, 18.0 + 18.0 * (i / 5) as f32))
            .chain([(8.0, 90.0), (26.0, 90.0)])
            .collect();
        assert_menu_k_layout(&state, (176.0, 204.0), &slots, 122.0, 180.0);
        assert!(state.data.is_empty());
        assert!(state.nodes((0.0, 0.0)).is_empty());
        state.bind_elephant(42, false);
        state.sync_elephant_chested(43, true);
        assert!(!state.slot_active(300));
        for chested in [false, true, false] {
            state.sync_elephant_chested(42, chested);
            assert!((300..325).all(|slot| state.slot_active(slot) == chested));
            assert!(state.slot_active(325));
            assert!(state.slot_active(326));
            assert!(state.slot_active(9));
            assert_eq!(state.incoming_slot(24), Some(324));
            assert_eq!(state.incoming_slot(27), Some(9));
            assert_eq!(state.wire_slot_count(), 63);
        }
    }

}
