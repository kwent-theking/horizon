//! Server-authoritative Apotheosis 8.9 reforging table.
use horizon_client::hud::{HudAtlas, HudBatch, rgba};

pub(super) const ID: &str = "apotheosis:reforging";
pub(super) const SIZE: (f32, f32) = (216.0, 240.0);
pub(super) const OWN_SLOTS: usize = 6;

const OWN_POSITIONS: [(f32, f32); OWN_SLOTS] = [
    (32.0, 32.0),
    (100.0, 32.0),
    (168.0, 32.0),
    (32.0, 89.0),
    (100.0, 89.0),
    (168.0, 89.0),
];

pub(super) fn slot_position(internal: usize) -> Option<(f32, f32)> {
    match internal {
        0..=8 => Some((28.0 + internal as f32 * 18.0, 216.0)),
        9..=35 => {
            let index = internal - 9;
            Some((
                28.0 + (index % 9) as f32 * 18.0,
                158.0 + (index / 9) as f32 * 18.0,
            ))
        }
        300..=305 => Some(OWN_POSITIONS[internal - 300]),
        _ => None,
    }
}

pub(super) struct View {
    pub(super) sigils: i32,
    pub(super) materials: i32,
    pub(super) levels: i32,
    pub(super) creative: bool,
    pub(super) has_results: bool,
}

#[derive(Default)]
pub(in crate::game) struct State {
    base_costs: [Option<i32>; 3],
}

impl State {
    pub(super) fn base_costs(&self) -> [Option<i32>; 3] {
        self.base_costs
    }

    pub(super) fn set_data(&mut self, id: i32, value: i32) {
        if let Ok(index) = usize::try_from(id)
            && let Some(cost) = self.base_costs.get_mut(index)
        {
            *cost = Some(value);
        }
    }

    fn cost_for(&self, choice: i32) -> Option<[i32; 3]> {
        let [Some(sigils), Some(materials), Some(levels)] = self.base_costs else {
            return None;
        };
        let multiplier = choice + 1;
        Some([
            sigils.saturating_mul(multiplier),
            materials.saturating_mul(multiplier),
            levels.saturating_mul(multiplier),
        ])
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        inventory: &str,
        view: View,
    ) {
        let border = rgba(110, 131, 136, 255);
        let background = rgba(23, 32, 36, 255);
        let card = rgba(31, 44, 49, 255);
        let slot_fill = rgba(16, 25, 29, 255);
        let main_text = rgba(239, 247, 244, 255);
        let muted_text = rgba(187, 209, 208, 255);
        let available = rgba(117, 227, 193, 255);
        let unavailable = rgba(255, 161, 140, 255);
        batch.fill(atlas, ox, oy, SIZE.0, SIZE.1, border);
        batch.fill(
            atlas,
            ox + 1.0,
            oy + 1.0,
            SIZE.0 - 2.0,
            SIZE.1 - 2.0,
            background,
        );
        batch.fill(atlas, ox + 10.0, oy + 6.0, 2.0, 10.0, available);
        batch.text(atlas, title, ox + 17.0, oy + 7.0, main_text, false);

        for (index, label) in ["Gear", "Rarity material", "Rebirth sigil"]
            .into_iter()
            .enumerate()
        {
            let (x, _) = OWN_POSITIONS[index];
            let width = HudBatch::text_width(atlas, label);
            batch.text(
                atlas,
                label,
                ox + x + 8.0 - width / 2.0,
                oy + 54.0,
                muted_text,
                false,
            );
        }
        batch.fill(atlas, ox + 8.0, oy + 68.0, SIZE.0 - 16.0, 1.0, border);
        let heading = if view.has_results {
            "Choose a result"
        } else {
            "Add gear and rarity material"
        };
        batch.text(atlas, heading, ox + 9.0, oy + 75.0, main_text, false);

        for (index, &(x, _)) in OWN_POSITIONS[3..].iter().enumerate() {
            let left = ox + x - 23.0;
            batch.fill(atlas, left, oy + 86.0, 62.0, 56.0, card);
            let Some(cost) = self.cost_for(index as i32).filter(|_| view.has_results) else {
                continue;
            };
            let supplied = [view.sigils, view.materials, view.levels];
            let affordable =
                std::array::from_fn::<_, 3, _>(|i| view.creative || supplied[i] >= cost[i]);
            if affordable.into_iter().all(|enough| enough) {
                batch.fill(atlas, left, oy + 86.0, 62.0, 1.0, available);
            }
            for (i, label) in ["Sigils", "Mats", "Lvl"].into_iter().enumerate() {
                let color = if affordable[i] {
                    muted_text
                } else {
                    unavailable
                };
                let cost_label = format!("{label} {}", cost[i]);
                batch.text(
                    atlas,
                    &cost_label,
                    left + 4.0,
                    oy + 110.0 + i as f32 * 10.0,
                    color,
                    false,
                );
            }
        }

        batch.text(atlas, inventory, ox + 28.0, oy + 146.0, main_text, false);
        for slot in (0..36).chain(300..300 + OWN_SLOTS) {
            let (x, y) = slot_position(slot).expect("reforging slot position");
            batch.fill(atlas, ox + x - 1.0, oy + y - 1.0, 18.0, 18.0, border);
            batch.fill(atlas, ox + x, oy + y, 16.0, 16.0, slot_fill);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reforging_costs_use_the_server_data_and_scale_with_the_choice() {
        let mut state = State::default();
        assert_eq!(state.cost_for(0), None);

        state.set_data(2, 40_000);
        state.set_data(0, 2);
        state.set_data(9, 50);
        assert_eq!(state.cost_for(0), None);

        state.set_data(1, 4);
        assert_eq!(state.cost_for(0), Some([2, 4, 40_000]));
        assert_eq!(state.cost_for(2), Some([6, 12, 120_000]));
    }

    #[test]
    fn reforging_positions_cover_the_six_menu_slots_and_player_inventory() {
        assert_eq!(slot_position(300), Some((32.0, 32.0)));
        assert_eq!(slot_position(305), Some((168.0, 89.0)));
        assert_eq!(slot_position(306), None);
        assert_eq!(slot_position(0), Some((28.0, 216.0)));
        assert_eq!(slot_position(9), Some((28.0, 158.0)));
        assert_eq!(slot_position(35), Some((172.0, 194.0)));
        assert_eq!(slot_position(36), None);
    }
}
