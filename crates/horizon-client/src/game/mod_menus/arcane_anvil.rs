//! Server-authoritative Arcane Anvil screen for Iron's Spells 'n Spellbooks 1.21.1.
use horizon_client::hud::{HudAtlas, HudBatch, rgba};

pub(super) const ID: &str = "irons_spellbooks:arcane_anvil_menu";
pub(super) const SIZE: (f32, f32) = (176.0, 166.0);
pub(super) const OWN_SLOTS: usize = 3;

const OWN_POSITIONS: [(f32, f32); OWN_SLOTS] = [(27.0, 47.0), (76.0, 47.0), (134.0, 47.0)];

pub(super) fn slot_position(internal: usize) -> Option<(f32, f32)> {
    match internal {
        0..=8 => Some((8.0 + internal as f32 * 18.0, 142.0)),
        9..=35 => {
            let index = internal - 9;
            Some((
                8.0 + (index % 9) as f32 * 18.0,
                84.0 + (index / 9) as f32 * 18.0,
            ))
        }
        300.. => OWN_POSITIONS.get(internal - 300).copied(),
        _ => None,
    }
}

pub(super) fn draw(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    title: &str,
    inventory_title: &str,
) {
    let frame = rgba(86, 89, 110, 255);
    let surface = rgba(22, 24, 31, 255);
    let plate = rgba(32, 34, 44, 255);
    let well = rgba(13, 14, 19, 255);
    let ink = rgba(236, 237, 243, 255);
    let muted = rgba(197, 199, 209, 255);
    let accent = rgba(154, 134, 255, 255);

    batch.fill(atlas, ox, oy, SIZE.0, SIZE.1, frame);
    batch.fill(
        atlas,
        ox + 1.0,
        oy + 1.0,
        SIZE.0 - 2.0,
        SIZE.1 - 2.0,
        surface,
    );
    batch.text(atlas, title, ox + 8.0, oy + 9.0, ink, false);
    batch.fill(atlas, ox + 8.0, oy + 32.0, 160.0, 35.0, plate);
    batch.text(atlas, inventory_title, ox + 8.0, oy + 72.0, muted, false);

    for slot in (0..36).chain(300..300 + OWN_SLOTS) {
        let (x, y) = slot_position(slot).expect("arcane anvil slot position");
        let border = if slot == 302 { accent } else { frame };
        batch.fill(atlas, ox + x - 1.0, oy + y - 1.0, 18.0, 18.0, border);
        batch.fill(atlas, ox + x, oy + y, 16.0, 16.0, well);
    }

    batch.fill(atlas, ox + 56.0, oy + 54.0, 8.0, 2.0, muted);
    batch.fill(atlas, ox + 59.0, oy + 51.0, 2.0, 8.0, muted);
    batch.fill(atlas, ox + 104.0, oy + 54.0, 16.0, 2.0, muted);
    for step in 0..4 {
        let offset = step as f32;
        batch.fill(
            atlas,
            ox + 116.0 + offset,
            oy + 50.0 + offset,
            2.0,
            2.0,
            muted,
        );
        batch.fill(
            atlas,
            ox + 116.0 + offset,
            oy + 58.0 - offset,
            2.0,
            2.0,
            muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcane_anvil_positions_cover_the_three_menu_slots_and_player_inventory() {
        assert_eq!(slot_position(300), Some((27.0, 47.0)));
        assert_eq!(slot_position(301), Some((76.0, 47.0)));
        assert_eq!(slot_position(302), Some((134.0, 47.0)));
        assert_eq!(slot_position(303), None);
        assert_eq!(slot_position(0), Some((8.0, 142.0)));
        assert_eq!(slot_position(8), Some((152.0, 142.0)));
        assert_eq!(slot_position(9), Some((8.0, 84.0)));
        assert_eq!(slot_position(35), Some((152.0, 120.0)));
        assert_eq!(slot_position(36), None);
    }
}
