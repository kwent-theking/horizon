//! Shared backdrops for generic mod menu renderers.

use horizon_client::hud::{HudAtlas, HudBatch};

use super::ae2_machines::{recessed_panel, slot_frame};

/// What to draw beside the Java texture when the menu is wider than the texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SidePanel {
    /// Everything between the texture edge and the menu edge.
    Remainder,
    /// A panel at this menu-relative rectangle, sized to the Horizon-only controls.
    Rect([f32; 4]),
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Background {
    sprite: &'static str,
    source: [f32; 4],
    sheet: [f32; 2],
}

impl Background {
    const fn new(sprite: &'static str, w: f32, h: f32, tw: f32, th: f32) -> Self {
        Self {
            sprite,
            source: [0.0, 0.0, w, h],
            sheet: [tw, th],
        }
    }

    fn blit(self, batch: &mut HudBatch, atlas: &HudAtlas, (x, y): (f32, f32)) -> bool {
        let Some(mut rect) = atlas.sprites.get(self.sprite).copied() else {
            return false;
        };
        // Normalize against Java's sheet dimensions. The HUD atlas may downsample the PNG.
        let [u, v, w, h] = self.source;
        let du = (rect.u1 - rect.u0) / self.sheet[0];
        let dv = (rect.v1 - rect.v0) / self.sheet[1];
        rect.u0 += u * du;
        rect.v0 += v * dv;
        rect.u1 = rect.u0 + w * du;
        rect.v1 = rect.v0 + h * dv;
        batch.rect_uv(x, y, w, h, rect, u32::MAX);
        true
    }
}

fn background(id: &str) -> Option<Background> {
    Some(match id {
        "ae2:cellworkbench" => {
            Background::new("ae2:guis/cellworkbench", 176.0, 253.0, 256.0, 256.0)
        }
        "ae2:interface" => Background::new("ae2:guis/interface", 176.0, 207.0, 256.0, 256.0),
        "ae2:pattern_provider" => {
            Background::new("ae2:guis/pattern_provider", 176.0, 215.0, 256.0, 256.0)
        }
        "aether:altar" => Background::new("aether:gui/menu/altar", 176.0, 166.0, 256.0, 256.0),
        "aether:freezer" => Background::new("aether:gui/menu/freezer", 176.0, 166.0, 256.0, 256.0),
        "aether:incubator" => {
            Background::new("aether:gui/menu/incubator", 176.0, 166.0, 256.0, 256.0)
        }
        "cataclysm:weapon_fusion" => {
            Background::new("cataclysm:gui/fusion", 176.0, 166.0, 256.0, 256.0)
        }
        "createfood:cloth_sack" | "createfood:cloth_sack_item" => {
            Background::new("createfood:gui/cloth_sack", 176.0, 168.0, 256.0, 256.0)
        }
        "createfood:ration_box" | "createfood:ration_box_item" => {
            Background::new("createfood:gui/ration_box", 176.0, 168.0, 256.0, 256.0)
        }
        "deep_aether:combiner_menu" => {
            Background::new("deep_aether:gui/combiner_gui", 176.0, 166.0, 256.0, 256.0)
        }
        "graveyard:ossuary_screen_handler" => {
            Background::new("gui/container/stonecutter", 176.0, 166.0, 256.0, 256.0)
        }
        "mowziesmobs:sculptor_trade" => {
            Background::new("mowziesmobs:gui/container/umvuthi_trade", 176.0, 166.0, 256.0, 256.0)
        }
        "mowziesmobs:umvuthana_trade" => {
            Background::new("mowziesmobs:gui/container/umvuthana", 176.0, 166.0, 256.0, 256.0)
        }
        "naturalist:elephant" => {
            Background::new("naturalist:gui/container/elephant", 176.0, 204.0, 288.0, 288.0)
        }
        "apotheosis:augmenting" => {
            Background::new("apotheosis:gui/augmenting", 176.0, 222.0, 256.0, 307.0)
        }
        "apotheosis:gem_cutting" => {
            Background::new("apotheosis:gui/gem_cutting", 176.0, 180.0, 256.0, 256.0)
        }
        "apotheosis:salvage" => {
            Background::new("apotheosis:gui/salvage", 176.0, 174.0, 256.0, 256.0)
        }
        "apothic_enchanting:library" => {
            Background::new("apothic_enchanting:gui/library", 176.0, 230.0, 307.0, 256.0)
        }
        "chipped:workbench" => {
            Background::new("chipped:gui/container/workbench", 256.0, 256.0, 256.0, 256.0)
        }
        "computercraft:disk_drive" => {
            Background::new("computercraft:gui/disk_drive", 176.0, 166.0, 256.0, 256.0)
        }
        "computercraft:printer" => {
            Background::new("computercraft:gui/printer", 176.0, 166.0, 256.0, 256.0)
        }
        "irons_spellbooks:inscription_table_menu" => {
            Background::new("irons_spellbooks:gui/inscription_table", 256.0, 166.0, 256.0, 256.0)
        }
        "irons_spellbooks:scroll_forge_menu" => {
            Background::new("irons_spellbooks:gui/scroll_forge", 218.0, 166.0, 256.0, 256.0)
        }
        "supplementaries:notice_board" => {
            Background::new("supplementaries:gui/notice_board_gui", 176.0, 166.0, 256.0, 256.0)
        }
        "supplementaries:pulley_block" => {
            Background::new("supplementaries:gui/pulley_block_gui", 176.0, 166.0, 256.0, 256.0)
        }
        "supplementaries:safe" => {
            Background::new("gui/container/shulker_box", 176.0, 166.0, 256.0, 256.0)
        }
        _ => return None,
    })
}

pub(super) fn texture_width(id: &str) -> Option<f32> {
    background(id).map(|background| background.source[2])
}

#[cfg(test)]
pub(super) fn sprite_name(id: &str) -> Option<&'static str> {
    background(id).map(|background| background.sprite)
}

pub(super) fn draw<I: IntoIterator<Item = (f32, f32)>>(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    origin @ (ox, oy): (f32, f32),
    (w, h): (f32, f32),
    id: &str,
    side: SidePanel,
    slots: impl FnOnce() -> I,
) -> bool {
    let background = background(id);
    if background.is_none() && !matches!(id, "create:schematic_table" | "create:schematicannon") {
        return false;
    }

    let textured = background.filter(|background| background.blit(batch, atlas, origin));
    match textured {
        Some(background) => {
            let [_, _, width, _] = background.source;
            // Keep the Horizon-only controls beside the Java panel.
            let panel = match side {
                SidePanel::Remainder => (width < w).then_some([width, 0.0, w - width, h]),
                SidePanel::Rect(rect) => Some(rect),
                SidePanel::Hidden => None,
            };
            if let Some([x, y, panel_w, panel_h]) = panel {
                recessed_panel(batch, atlas, [ox + x, oy + y, panel_w, panel_h], 0xffc6c6c6);
            }
        }
        None => recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6),
    }
    draw_slot_frames(batch, atlas, origin, textured, slots());
    true
}

fn draw_slot_frames(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    textured: Option<Background>,
    slots: impl IntoIterator<Item = (f32, f32)>,
) {
    for (x, y) in slots {
        // Slots outside the blit, such as AE2's upgrade and toolbox slots,
        // need their own frame even when the main background is available.
        if textured.is_none_or(|background| {
            let [_, _, w, h] = background.source;
            x < 1.0 || y < 1.0 || x + 17.0 > w || y + 17.0 > h
        }) {
            slot_frame(batch, atlas, ox + x, oy + y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::mod_menus::{Menu, own_slot_id};

    #[test]
    fn generic_background_regions_match_java_screens() {
        let cases = [
            // CellWorkbenchScreen.java and screens/cell_workbench.json.
            (
                "ae2:cellworkbench",
                "ae2:guis/cellworkbench",
                [0.0, 0.0, 176.0, 253.0],
                [256.0, 256.0],
            ),
            // InterfaceScreen.java and screens/interface.json.
            (
                "ae2:interface",
                "ae2:guis/interface",
                [0.0, 0.0, 176.0, 207.0],
                [256.0, 256.0],
            ),
            // PatternProviderScreen.java and screens/pattern_provider.json.
            (
                "ae2:pattern_provider",
                "ae2:guis/pattern_provider",
                [0.0, 0.0, 176.0, 215.0],
                [256.0, 256.0],
            ),
            // AltarScreen and AbstractAetherFurnaceScreen.
            (
                "aether:altar",
                "aether:gui/menu/altar",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // FreezerScreen and AbstractAetherFurnaceScreen.
            (
                "aether:freezer",
                "aether:gui/menu/freezer",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // IncubatorScreen and AbstractRecipeBookScreen.
            (
                "aether:incubator",
                "aether:gui/menu/incubator",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // AugmentingScreen.java.
            (
                "apotheosis:augmenting",
                "apotheosis:gui/augmenting",
                [0.0, 0.0, 176.0, 222.0],
                [256.0, 307.0],
            ),
            // GemCuttingScreen.java.
            (
                "apotheosis:gem_cutting",
                "apotheosis:gui/gem_cutting",
                [0.0, 0.0, 176.0, 180.0],
                [256.0, 256.0],
            ),
            // SalvagingScreen.java.
            (
                "apotheosis:salvage",
                "apotheosis:gui/salvage",
                [0.0, 0.0, 176.0, 174.0],
                [256.0, 256.0],
            ),
            // EnchLibraryScreen.
            (
                "apothic_enchanting:library",
                "apothic_enchanting:gui/library",
                [0.0, 0.0, 176.0, 230.0],
                [307.0, 256.0],
            ),
            // WorkbenchScreen.
            (
                "chipped:workbench",
                "chipped:gui/container/workbench",
                [0.0, 0.0, 256.0, 256.0],
                [256.0, 256.0],
            ),
            // InscriptionTableScreen.
            (
                "irons_spellbooks:inscription_table_menu",
                "irons_spellbooks:gui/inscription_table",
                [0.0, 0.0, 256.0, 166.0],
                [256.0, 256.0],
            ),
            // ScrollForgeScreen.
            (
                "irons_spellbooks:scroll_forge_menu",
                "irons_spellbooks:gui/scroll_forge",
                [0.0, 0.0, 218.0, 166.0],
                [256.0, 256.0],
            ),
            // NoticeBoardScreen and ModTextures.
            (
                "supplementaries:notice_board",
                "supplementaries:gui/notice_board_gui",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // PulleyScreen and ModTextures.
            (
                "supplementaries:pulley_block",
                "supplementaries:gui/pulley_block_gui",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // SafeContainerMenu extends ShulkerBoxMenu. ShulkerBoxScreen supplies the backdrop.
            (
                "supplementaries:safe",
                "gui/container/shulker_box",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
        ];
        for (id, sprite, source, sheet) in cases {
            assert_eq!(
                background(id),
                Some(Background { sprite, source, sheet }),
                "{id}"
            );
        }
        assert_eq!(background("ae2:inscriber"), None);
    }

    #[test]
    fn batch_k_backdrops_match_java_regions_and_sheet_sizes() {
        let cases = [
            // GUIWeponfusion and ItemCombinerScreen.
            (
                "cataclysm:weapon_fusion",
                "cataclysm:gui/fusion",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // ClothSackBlockScreen.
            (
                "createfood:cloth_sack",
                "createfood:gui/cloth_sack",
                [0.0, 0.0, 176.0, 168.0],
                [256.0, 256.0],
            ),
            // ClothSackItemScreen.
            (
                "createfood:cloth_sack_item",
                "createfood:gui/cloth_sack",
                [0.0, 0.0, 176.0, 168.0],
                [256.0, 256.0],
            ),
            // RationBoxBlockScreen.
            (
                "createfood:ration_box",
                "createfood:gui/ration_box",
                [0.0, 0.0, 176.0, 168.0],
                [256.0, 256.0],
            ),
            // RationBoxItemScreen.
            (
                "createfood:ration_box_item",
                "createfood:gui/ration_box",
                [0.0, 0.0, 176.0, 168.0],
                [256.0, 256.0],
            ),
            // CombinerScreen and AbstractRecipeBookScreen.
            (
                "deep_aether:combiner_menu",
                "deep_aether:gui/combiner_gui",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // OssuaryScreen.
            (
                "graveyard:ossuary_screen_handler",
                "gui/container/stonecutter",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // GuiSculptorTrade.
            (
                "mowziesmobs:sculptor_trade",
                "mowziesmobs:gui/container/umvuthi_trade",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // GuiUmvuthanaTrade.
            (
                "mowziesmobs:umvuthana_trade",
                "mowziesmobs:gui/container/umvuthana",
                [0.0, 0.0, 176.0, 166.0],
                [256.0, 256.0],
            ),
            // ElephantInventoryScreen.
            (
                "naturalist:elephant",
                "naturalist:gui/container/elephant",
                [0.0, 0.0, 176.0, 204.0],
                [288.0, 288.0],
            ),
        ];
        for (id, sprite, source, sheet) in cases {
            assert_eq!(
                background(id),
                Some(Background { sprite, source, sheet }),
                "{id}"
            );
        }
    }

    #[test]
    fn generic_background_fallback_frames_every_placed_altar_slot() {
        // AbstractAetherFurnaceMenu gives the three machine slots and both player grids.
        let id = "aether:altar";
        let menu = Menu::open(id, None, &[], None).unwrap();
        let atlas = HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets")).unwrap();
        let mut batch = HudBatch::new([1280, 720]);
        let origin = (10.0, 20.0);
        let slots = (0..36)
            .chain((0..menu.slot_count()).map(own_slot_id))
            .filter_map(|slot| menu.slot_position(slot));
        let mut panel = HudBatch::new([1280, 720]);
        recessed_panel(&mut panel, &atlas, [10.0, 20.0, 176.0, 166.0], 0xffc6c6c6);

        assert!(draw(
            &mut batch,
            &atlas,
            origin,
            menu.size(),
            id,
            SidePanel::Remainder,
            || slots,
        ));
        let frames = &batch.vertices[panel.vertices.len()..];
        let expected = (0..9)
            .map(|i| (8 + i * 18, 142))
            .chain((0..27).map(|i| (8 + i % 9 * 18, 84 + i / 9 * 18)))
            .chain([(56, 17), (56, 53), (116, 35)]);
        assert_eq!(frames.len(), 39 * 18);
        for (frame, (x, y)) in frames.chunks_exact(18).zip(expected) {
            assert_eq!(frame[0].pos, [x as f32 + 9.0, y as f32 + 19.0]);
            assert_eq!(frame[2].pos, [x as f32 + 27.0, y as f32 + 37.0]);
        }
    }

    #[test]
    fn generic_background_blit_keeps_java_size_and_sheet_crop() {
        let mut atlas = HudAtlas::build(std::path::Path::new("/nonexistent/horizon-test-assets")).unwrap();
        let background = background("apotheosis:augmenting").unwrap();
        let sprite = atlas.sprites["horizon/map0"];
        atlas.sprites.insert(background.sprite.into(), sprite);
        let mut batch = HudBatch::new([1280, 720]);
        assert!(draw(
            &mut batch,
            &atlas,
            (10.0, 20.0),
            (176.0, 222.0),
            "apotheosis:augmenting",
            SidePanel::Remainder,
            || [(8.0, 140.0)],
        ));
        assert_eq!(batch.vertices.len(), 6);
        assert_eq!(batch.vertices[0].pos, [10.0, 20.0]);
        assert_eq!(batch.vertices[2].pos, [186.0, 242.0]);
        let [u, v] = batch.vertices[2].uv;
        assert!((u - (sprite.u0 + (sprite.u1 - sprite.u0) * 176.0 / 256.0)).abs() < 1e-6);
        assert!((v - (sprite.v0 + (sprite.v1 - sprite.v0) * 222.0 / 307.0)).abs() < 1e-6);
    }
}
