//! Root glue for Create menus: schedule ghost icons and edits, and the Stock
//! Keeper category filter conversion between persistent NBT and 767 wire bytes.

use super::ae2::Click;
use super::{Game, Menu, create_menus};
use horizon_client::{hud::HudBatch, items::ItemStack};
use horizon_protocol::{
    buf::Writer,
    item::{Stack, WirePatch},
};
use horizon_world::nbt::Tag;

const OWN_SLOT_BASE: usize = 300;
const GHOST_SLOT_SIZE: f32 = 16.0;
/// `custom_name` in 1.21.1's data component registration order.
const CUSTOM_NAME_767: i32 = 5;
const EMPTY_PATCH_767: [u8; 2] = [0, 0];

impl Game<'_> {
    /// A persistent `{id, count, components}` stack as a 767 stack with its exact
    /// patch bytes, only when every component is one this can encode exactly
    /// (none, or a literal `minecraft:custom_name`). Anything else stays unresolved.
    fn create_wire_stack(&self, persistent: &Tag) -> Option<(Stack, Vec<u8>)> {
        let registry = self.remote.as_ref()?.builtin.get("minecraft:item")?;
        resolve_wire_stack(persistent, |id| registry.id(id))
    }

    /// The carried stack as a count-1 persistent ghost tag. Refused when the
    /// server patch holds components the item codec cannot represent.
    fn create_carried_tag(&self) -> Option<(ItemStack, Tag)> {
        let mut stack = self.carried.clone()?;
        stack.count = 1;
        if let Some(patch) = stack.wire_patch()
            && WirePatch::original_767(&patch).is_some_and(|original| original != EMPTY_PATCH_767)
            && horizon_items::item_data::encode_components(&stack).is_none()
        {
            return None;
        }
        let tag = horizon_items::item_nbt::item_to_nbt(&stack);
        Some((stack, tag))
    }

    /// A carried category filter, accepted only when its exact 767 encoding equals
    /// the one derived from the persistent tag.
    fn create_carried_filter(&self) -> Option<(Tag, (Stack, Vec<u8>))> {
        let (stack, tag) = self.create_carried_tag()?;
        let resolved = self.create_wire_stack(&tag)?;
        (self.menu_stack_767(Some(&stack))? == resolved.1).then_some((tag, resolved))
    }

    /// A real left click on a ghost slot with a carried stack: Schedule ghosts
    /// and the Stock Keeper category filter. Never runs from server snapshots.
    pub(super) fn create_ghost_click(&mut self, pos: (f32, f32), button: u8) {
        if button != 0 || self.carried.is_none() {
            return;
        }
        let Some(Menu::Create(state)) = self.mod_menu() else {
            return;
        };
        let variant = state.variant;
        let slots = match variant {
            create_menus::Variant::Schedule => state.schedule_ghost_items().len(),
            create_menus::Variant::StockKeeperCategory => 1,
            _ => return,
        };
        let Some(slot) = (0..slots).find(|own| {
            state
                .slot_position(OWN_SLOT_BASE + own)
                .is_some_and(|(x, y)| {
                    pos.0 >= x
                        && pos.0 < x + GHOST_SLOT_SIZE
                        && pos.1 >= y
                        && pos.1 < y + GHOST_SLOT_SIZE
                })
        }) else {
            return;
        };
        if variant == create_menus::Variant::Schedule {
            let Some((_, tag)) = self.create_carried_tag() else {
                return;
            };
            if let Some(Menu::Create(state)) = self.mod_menu_mut() {
                state.edit_schedule_ghost(slot, tag);
            }
        } else if let Some((tag, resolved)) = self.create_carried_filter()
            && let Some(Menu::Create(state)) = self.mod_menu_mut()
        {
            state.set_category_stack(tag, Some(resolved));
        }
    }

    /// Resolves hydrated Stock Keeper categories to wire stacks where lossless.
    pub(super) fn resolve_create_categories(&mut self) {
        let mut menu = self
            .remote
            .as_mut()
            .and_then(|remote| remote.mod_menu.take());
        if let Some(Menu::Create(state)) = menu.as_mut() {
            state.resolve_categories(|tag| self.create_wire_stack(tag));
        }
        if let Some(remote) = self.remote.as_mut() {
            remote.mod_menu = menu;
        }
    }

    /// Sends the category packet on Apply (`closing` false) or on menu close.
    pub(super) fn flush_create_categories(&mut self, closing: bool) -> bool {
        let mut menu = self
            .remote
            .as_mut()
            .and_then(|remote| remote.mod_menu.take());
        let click = match menu.as_mut() {
            Some(Menu::Create(state)) if state.variant == create_menus::Variant::StockKeeperCategory => {
                if closing {
                    state.close_categories(|tag| self.create_wire_stack(tag))
                } else if state.take_category_apply() {
                    state.flush_categories(|tag| self.create_wire_stack(tag))
                } else {
                    Click::Ignored
                }
            }
            _ => Click::Ignored,
        };
        if let Some(remote) = self.remote.as_mut() {
            remote.mod_menu = menu;
        }
        self.send_storage_action(click)
    }

    /// Draws schedule ghost icons from the retained persistent tags.
    pub(super) fn draw_create_ghosts(
        &self,
        batch: &mut HudBatch,
        state: &create_menus::State,
        (ox, oy): (f32, f32),
    ) {
        for (own, tag) in state.schedule_ghost_items().into_iter().enumerate() {
            let Some(stack) = tag.and_then(horizon_items::item_nbt::item_from_nbt) else {
                continue;
            };
            if let Some((x, y)) = state.slot_position(OWN_SLOT_BASE + own) {
                self.draw_item(batch, &stack, ox + x, oy + y);
            }
        }
    }
}

fn resolve_wire_stack(
    persistent: &Tag,
    item_id: impl FnOnce(&str) -> Option<i32>,
) -> Option<(Stack, Vec<u8>)> {
    let Some(Tag::String(id)) = persistent.get("id") else {
        return None;
    };
    let count = match persistent.get("count") {
        Some(Tag::Int(count)) if *count > 0 => *count,
        _ => return None,
    };
    let name = match persistent.get("components") {
        None => None,
        Some(Tag::Compound(components)) => {
            let mut name = None;
            for (key, value) in components {
                match (key.to_string_lossy().as_str(), value) {
                    ("minecraft:custom_name", Tag::String(_)) => name = Some(value),
                    _ => return None,
                }
            }
            name
        }
        Some(_) => return None,
    };
    let item = item_id(&id.to_string_lossy()).filter(|item| *item >= 0)?;
    let mut writer = Writer::new();
    writer.varint(count);
    writer.varint(item);
    writer.varint(i32::from(name.is_some()));
    writer.varint(0);
    if let Some(name) = name {
        writer.varint(CUSTOM_NAME_767);
        writer.nbt(name);
    }
    Some((Stack::new(item, count), writer.data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack_tag(components: Option<Tag>) -> Tag {
        let mut entries = vec![
            ("id", Tag::String("minecraft:stone".into())),
            ("count", Tag::Int(2)),
        ];
        if let Some(components) = components {
            entries.push(("components", components));
        }
        Tag::compound(entries)
    }

    fn stone_only(id: &str) -> Option<i32> {
        (id == "minecraft:stone").then_some(1)
    }

    #[test]
    fn wire_stack_without_components_encodes_an_empty_767_patch() {
        let (stack, bytes) = resolve_wire_stack(&stack_tag(None), stone_only).unwrap();
        assert_eq!(stack, Stack::new(1, 2));
        assert_eq!(bytes, [2, 1, 0, 0]);
        assert_eq!(&bytes[2..], EMPTY_PATCH_767);
    }

    #[test]
    fn wire_stack_with_empty_components_compound_matches_no_components() {
        let empty = stack_tag(Some(Tag::Compound(Default::default())));
        assert_eq!(
            resolve_wire_stack(&empty, stone_only),
            resolve_wire_stack(&stack_tag(None), stone_only)
        );
    }

    #[test]
    fn wire_stack_with_only_custom_name_adds_component_five_and_network_nbt() {
        let tag = stack_tag(Some(Tag::compound([(
            "minecraft:custom_name",
            Tag::String("abc".into()),
        )])));
        let (stack, bytes) = resolve_wire_stack(&tag, stone_only).unwrap();
        assert_eq!(stack, Stack::new(1, 2));
        // count, item, added = 1, removed = 0, id 5, nameless String tag "abc".
        assert_eq!(bytes, [2, 1, 1, 0, 5, 8, 0, 3, b'a', b'b', b'c']);
    }

    #[test]
    fn wire_stack_with_any_other_component_stays_unresolved() {
        let enchanted = stack_tag(Some(Tag::compound([(
            "minecraft:damage",
            Tag::Int(3),
        )])));
        assert_eq!(resolve_wire_stack(&enchanted, stone_only), None);
        let mixed = stack_tag(Some(Tag::compound([
            ("minecraft:custom_name", Tag::String("abc".into())),
            ("minecraft:damage", Tag::Int(3)),
        ])));
        assert_eq!(resolve_wire_stack(&mixed, stone_only), None);
        let non_text_name = stack_tag(Some(Tag::compound([(
            "minecraft:custom_name",
            Tag::Int(1),
        )])));
        assert_eq!(resolve_wire_stack(&non_text_name, stone_only), None);
    }

    #[test]
    fn wire_stack_rejects_missing_registry_item_and_bad_counts() {
        let unknown = Tag::compound([
            ("id", Tag::String("minecraft:nothing".into())),
            ("count", Tag::Int(1)),
        ]);
        assert_eq!(resolve_wire_stack(&unknown, stone_only), None);
        assert_eq!(resolve_wire_stack(&stack_tag(None), |_| Some(-1)), None);
        let zero = Tag::compound([
            ("id", Tag::String("minecraft:stone".into())),
            ("count", Tag::Int(0)),
        ]);
        assert_eq!(resolve_wire_stack(&zero, stone_only), None);
    }
}
