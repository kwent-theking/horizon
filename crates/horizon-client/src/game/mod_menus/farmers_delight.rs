//! Farmer's Delight 1.21.1 Cooking Pot screen and synchronized menu data.
use horizon_client_render::hud::{HudAtlas, HudBatch, rgba};

pub(super) const ID: &str = "farmersdelight:cooking_pot";
pub(super) const SIZE: (f32, f32) = (176.0, 166.0);
pub(super) const OWN_SLOTS: usize = 9;

const BACKGROUND: &str = "farmersdelight:gui/cooking_pot";
const BOWL: &str = "farmersdelight:item/empty_container_slot_bowl";
const MACHINE_SLOTS: [(f32, f32); OWN_SLOTS] = [
    (30.0, 17.0),
    (48.0, 17.0),
    (66.0, 17.0),
    (30.0, 35.0),
    (48.0, 35.0),
    (66.0, 35.0),
    (124.0, 26.0),
    (92.0, 55.0),
    (124.0, 55.0),
];

pub(super) fn slot_position(internal: usize) -> Option<(f32, f32)> {
    match internal {
        0..9 => Some((8.0 + internal as f32 * 18.0, 142.0)),
        9..36 => {
            let index = internal - 9;
            Some((
                8.0 + (index % 9) as f32 * 18.0,
                84.0 + (index / 9) as f32 * 18.0,
            ))
        }
        300.. => MACHINE_SLOTS.get(internal - 300).copied(),
        _ => None,
    }
}

#[derive(Default)]
pub(in crate::game) struct State {
    elapsed: i32,
    total: i32,
}

impl State {
    pub(super) fn set_data(&mut self, id: i32, value: i32) {
        match id {
            0 => self.elapsed = value,
            1 => self.total = value,
            _ => {}
        }
    }

    pub(super) fn cook_times(&self) -> (i32, i32) {
        (self.elapsed, self.total)
    }

    fn progress_width(&self) -> i32 {
        let (elapsed, total) = self.cook_times();
        if total <= 0 {
            return 1;
        }
        1 + (i64::from(elapsed.clamp(0, total)) * 24 / i64::from(total)) as i32
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        inventory: &str,
        heated: bool,
    ) {
        let progress = self.progress_width() as f32;
        if let Some(texture) = atlas.sprites.get(BACKGROUND).copied() {
            let du = (texture.u1 - texture.u0) / texture.w as f32;
            let dv = (texture.v1 - texture.v0) / texture.h as f32;
            let mut blit = |[u, v, w, h]: [f32; 4], (x, y): (f32, f32)| {
                let mut region = texture;
                region.u0 += u * du;
                region.v0 += v * dv;
                region.u1 = region.u0 + w * du;
                region.v1 = region.v0 + h * dv;
                batch.rect_uv(ox + x, oy + y, w, h, region, u32::MAX);
            };
            blit([0.0, 0.0, SIZE.0, SIZE.1], (0.0, 0.0));
            if heated {
                blit([176.0, 0.0, 17.0, 15.0], (47.0, 55.0));
            }
            blit([176.0, 15.0, progress, 17.0], (89.0, 25.0));
        } else {
            draw_fallback(batch, atlas, (ox, oy), progress, heated);
        }

        let label = rgba(64, 64, 64, 255);
        batch.text(atlas, title, ox + 28.0, oy + 6.0, label, false);
        batch.text(atlas, inventory, ox + 8.0, oy + 72.0, label, false);
    }
}

pub(super) fn draw_empty_container_slot(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
) {
    let (x, y) = MACHINE_SLOTS[7];
    if atlas.sprites.contains_key(BOWL) {
        batch.sprite_scaled(atlas, BOWL, ox + x, oy + y, 16.0, 16.0, u32::MAX);
    } else {
        let bowl = rgba(100, 90, 78, 255);
        batch.fill(atlas, ox + x + 3.0, oy + y + 6.0, 10.0, 2.0, bowl);
        batch.fill(atlas, ox + x + 4.0, oy + y + 8.0, 8.0, 2.0, bowl);
        batch.fill(atlas, ox + x + 6.0, oy + y + 10.0, 4.0, 1.0, bowl);
    }
}

fn draw_fallback(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    progress: f32,
    heated: bool,
) {
    let border = rgba(63, 56, 48, 255);
    let panel = rgba(218, 208, 190, 255);
    let empty = rgba(168, 153, 135, 255);
    batch.fill(atlas, ox, oy, SIZE.0, SIZE.1, border);
    batch.fill(atlas, ox + 1.0, oy + 1.0, SIZE.0 - 2.0, SIZE.1 - 2.0, panel);
    for (x, y) in (0..36).filter_map(slot_position).chain(MACHINE_SLOTS) {
        batch.fill(atlas, ox + x - 1.0, oy + y - 1.0, 18.0, 18.0, border);
        batch.fill(atlas, ox + x, oy + y, 16.0, 16.0, empty);
    }

    let heat = if heated {
        rgba(211, 93, 47, 255)
    } else {
        empty
    };
    for (x, height) in [(50.0, 5.0), (55.0, 9.0), (60.0, 6.0)] {
        batch.fill(atlas, ox + x, oy + 66.0 - height, 2.0, height, heat);
    }
    batch.fill(atlas, ox + 89.0, oy + 32.0, 25.0, 4.0, empty);
    batch.fill(
        atlas,
        ox + 89.0,
        oy + 32.0,
        progress,
        4.0,
        rgba(116, 103, 64, 255),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooking_pot_slot_positions_keep_the_serving_and_player_slots_distinct() {
        assert_eq!(slot_position(300), Some((30.0, 17.0)));
        assert_eq!(slot_position(305), Some((66.0, 35.0)));
        assert_eq!(slot_position(306), Some((124.0, 26.0)));
        assert_eq!(slot_position(307), Some((92.0, 55.0)));
        assert_eq!(slot_position(308), Some((124.0, 55.0)));
        assert_eq!(slot_position(309), None);
        assert_eq!(slot_position(9), Some((8.0, 84.0)));
        assert_eq!(slot_position(35), Some((152.0, 120.0)));
        assert_eq!(slot_position(0), Some((8.0, 142.0)));
        assert_eq!(slot_position(8), Some((152.0, 142.0)));
        assert_eq!(slot_position(36), None);
    }

    #[test]
    fn cooking_pot_progress_uses_two_independent_data_slots() {
        let mut state = State::default();
        state.set_data(0, 3);
        assert_eq!(state.progress_width(), 1);
        state.set_data(1, 10);
        state.set_data(2, 999);
        assert_eq!(state.cook_times(), (3, 10));
        assert_eq!(state.progress_width(), 8);
        state.set_data(0, 11);
        assert_eq!(state.progress_width(), 25);
        state.set_data(0, -1);
        assert_eq!(state.progress_width(), 1);
    }
}
