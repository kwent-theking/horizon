//! Server-sized container screens for Supplementaries 1.21.1.

use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_protocol::buf::Reader;

pub(super) const SIZE: (f32, f32) = (176.0, 166.0);
const CELL: f32 = 18.0;

#[derive(Clone, Copy)]
enum Container {
    LunchBasket,
    Sack,
}

impl Container {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "supplementaries:lunch_basket" => Some(Self::LunchBasket),
            "supplementaries:sack" => Some(Self::Sack),
            _ => None,
        }
    }

    fn capacity_limit(self) -> usize {
        match self {
            Self::LunchBasket => 9,
            Self::Sack => 27,
        }
    }

    fn appearance(self) -> (&'static str, u32) {
        match self {
            Self::LunchBasket => ("Lunch Basket", rgba(217, 159, 82, 255)),
            Self::Sack => ("Sack", rgba(147, 175, 129, 255)),
        }
    }
}

pub(in crate::game) struct State {
    container: Container,
    slots: usize,
    columns: usize,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Self> {
        let container = Container::from_id(id)?;
        let mut reader = Reader::new(extra);
        match reader.u8().ok()? {
            0 => {
                reader.varint().ok()?; // Entity ID.
            }
            1 => {
                reader.i64().ok()?; // Packed block position.
            }
            _ => return None,
        }
        let slots = usize::try_from(reader.i32().ok()?).ok()?;
        if reader.remaining() != 0 || !(1..=container.capacity_limit()).contains(&slots) {
            return None;
        }
        let columns = match slots {
            4 => 2,
            6 | 9 => 3,
            8 => 4,
            10 | 15 => 5,
            12 | 18 => 6,
            14 | 21 => 7,
            16 | 24 => 8,
            _ => slots.min(9),
        };
        Some(Self {
            container,
            slots,
            columns,
        })
    }

    pub(super) fn slot_count(&self) -> usize {
        self.slots
    }

    pub(super) fn wire_slots(&self) -> usize {
        self.slots.div_ceil(self.columns) * self.columns
    }

    pub(super) fn slot_position(&self, internal: usize) -> Option<(f32, f32)> {
        match internal {
            0..=8 => Some((8.0 + internal as f32 * CELL, 142.0)),
            9..=35 => {
                let index = internal - 9;
                Some((
                    8.0 + (index % 9) as f32 * CELL,
                    84.0 + (index / 9) as f32 * CELL,
                ))
            }
            300.. => {
                let index = internal - 300;
                if index >= self.slots {
                    return None;
                }
                let row = index / self.columns;
                let rows = self.slots.div_ceil(self.columns);
                Some((
                    89.0 - self.columns as f32 * 9.0 + (index % self.columns) as f32 * CELL,
                    44.0 - rows as f32 * 9.0 + row as f32 * CELL,
                ))
            }
            _ => None,
        }
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        inventory_title: &str,
    ) {
        let (fallback_title, accent) = self.container.appearance();
        let title = if title.is_empty() {
            fallback_title
        } else {
            title
        };
        let border = rgba(103, 112, 123, 255);
        let label = rgba(245, 246, 248, 255);
        batch.fill(atlas, ox, oy, SIZE.0, SIZE.1, border);
        batch.fill(
            atlas,
            ox + 1.0,
            oy + 1.0,
            SIZE.0 - 2.0,
            SIZE.1 - 2.0,
            rgba(25, 31, 40, 255),
        );
        batch.fill(
            atlas,
            ox + 5.0,
            oy + 15.0,
            SIZE.0 - 10.0,
            54.0,
            rgba(38, 47, 58, 255),
        );
        batch.fill(atlas, ox + 6.0, oy + 15.0, SIZE.0 - 12.0, 1.0, accent);

        let first = batch.vertices.len();
        let title_x = (SIZE.0 - HudBatch::text_width(atlas, title)) / 2.0;
        batch.text(atlas, title, ox + title_x.max(7.0), oy + 5.0, label, false);
        batch.clip_since(first, ox + 7.0, oy + 3.0, ox + SIZE.0 - 7.0, oy + 15.0);
        batch.text(atlas, inventory_title, ox + 8.0, oy + 72.0, label, false);

        for internal in (0..36).chain(300..300 + self.slots) {
            if let Some((x, y)) = self.slot_position(internal) {
                batch.fill(atlas, ox + x - 1.0, oy + y - 1.0, CELL, CELL, border);
                batch.fill(atlas, ox + x, oy + y, 16.0, 16.0, rgba(15, 19, 25, 255));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::{Writer, pack_block_pos};

    fn tile(slots: i32) -> Vec<u8> {
        let mut writer = Writer::new();
        writer.bool(true);
        writer.i64(pack_block_pos([104, 181, -82]));
        writer.i32(slots);
        writer.data
    }

    #[test]
    fn lunch_basket_uses_server_capacity_and_centres_two_rows() {
        let state = State::open("supplementaries:lunch_basket", &tile(6)).unwrap();
        assert_eq!(state.slot_count(), 6);
        assert_eq!(state.slot_position(300), Some((62.0, 26.0)));
        assert_eq!(state.slot_position(302), Some((98.0, 26.0)));
        assert_eq!(state.slot_position(305), Some((98.0, 44.0)));
        assert_eq!(state.slot_position(306), None);
        assert_eq!(state.slot_position(0), Some((8.0, 142.0)));
        assert_eq!(state.slot_position(9), Some((8.0, 84.0)));
        assert_eq!(state.slot_position(35), Some((152.0, 120.0)));
        assert_eq!(state.slot_position(36), None);
    }

    #[test]
    fn sack_renders_default_grid_and_hides_registered_padding_at_custom_capacity() {
        let state = State::open("supplementaries:sack", &tile(9)).unwrap();
        assert_eq!(state.slot_position(300), Some((62.0, 17.0)));
        assert_eq!(state.slot_position(308), Some((98.0, 53.0)));
        let state = State::open("supplementaries:sack", &tile(20)).unwrap();
        assert_eq!(state.slot_count(), 20);
        assert_eq!(state.wire_slots(), 27);
        assert_eq!(state.slot_position(308), Some((152.0, 17.0)));
        assert_eq!(state.slot_position(317), Some((152.0, 35.0)));
        assert_eq!(state.slot_position(318), Some((8.0, 53.0)));
        assert_eq!(state.slot_position(319), Some((26.0, 53.0)));
        assert_eq!(state.slot_position(320), None);
    }

    #[test]
    fn variable_containers_parse_entity_targets_and_reject_malformed_extra_data() {
        let mut entity = Writer::new();
        entity.bool(false);
        entity.varint(16_388);
        entity.i32(27);
        assert_eq!(
            State::open("supplementaries:sack", &entity.data)
                .unwrap()
                .slot_count(),
            27
        );
        assert!(State::open("supplementaries:lunch_basket", &entity.data).is_none());
        entity.u8(0);
        assert!(State::open("supplementaries:sack", &entity.data).is_none());
        assert!(State::open("supplementaries:sack", &tile(0)).is_none());
        assert!(State::open("supplementaries:sack", &tile(28)).is_none());
        assert!(State::open("supplementaries:sack", &tile(6)[..12]).is_none());
        assert!(State::open("supplementaries:safe", &tile(6)).is_none());
    }
}
