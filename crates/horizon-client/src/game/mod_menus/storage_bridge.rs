//! Root glue for Sophisticated Backpacks nested hosts and Tom's Storage sort metadata.

use super::{Game, Menu};
use horizon_protocol::buf::Reader;
use horizon_world::nbt::Tag;

fn component_int(components: Option<&Tag>, name: &str) -> Option<i32> {
    match components?.get(name)? {
        Tag::Int(value) => Some(*value),
        _ => None,
    }
}

fn component_uuid(components: Option<&Tag>) -> Option<u128> {
    let Tag::IntArray(parts) = components?.get("sophisticatedcore:storage_uuid")? else {
        return None;
    };
    if parts.len() != 4 {
        return None;
    }
    Some(
        parts
            .iter()
            .fold(0u128, |acc, part| (acc << 32) | u128::from(*part as u32)),
    )
}

fn nested_entry(contents: &Tag, slot: usize) -> Option<&Tag> {
    let Some(Tag::List(items)) = contents.get("inventory")?.get("Items") else {
        return None;
    };
    items.iter().find(|entry| match entry.get("Slot") {
        Some(Tag::Int(value)) => usize::try_from(*value).is_ok_and(|value| value == slot),
        Some(Tag::Byte(value)) => usize::from(*value as u8) == slot,
        _ => false,
    })
}

impl Game<'_> {
    /// Resolves a backpack opened inside the local player's root backpack from the root's
    /// retained UUID contents. Foreign entity and block hosts have no known root UUID, so
    /// they are never resolved from the local inventory.
    pub(super) fn sync_nested_backpack_host(&mut self) {
        let context = match self.mod_menu() {
            Some(Menu::Equipment(state)) => state.backpack_host_context(),
            _ => None,
        };
        let Some((None, None, Some(root_slot), Some(nested_slot))) = context else {
            return;
        };
        let root = match root_slot {
            504 => self.offhand.as_ref(),
            500..=503 => self.armor.get(root_slot - 500).and_then(Option::as_ref),
            slot => self.inventory.get(slot).and_then(Option::as_ref),
        };
        let root_uuid = root
            .and_then(|stack| Self::menu_component_value(stack, "sophisticatedcore:storage_uuid"))
            .and_then(|bytes| {
                let mut reader = Reader::new(&bytes);
                let uuid = reader.uuid().ok()?;
                (reader.remaining() == 0).then_some(uuid)
            });
        let Some(root_uuid) = root_uuid else {
            return;
        };
        let entry = match self.mod_menu() {
            Some(Menu::Equipment(state)) => state
                .backpack_contents(root_uuid)
                .and_then(|contents| nested_entry(contents, nested_slot))
                .cloned(),
            _ => None,
        };
        let Some(entry) = entry else {
            return;
        };
        let Some(Tag::String(id)) = entry.get("id") else {
            return;
        };
        let item = id.to_string_lossy();
        let components = entry.get("components");
        let size = |name| component_int(components, name).and_then(|v| usize::try_from(v).ok());
        let inventory = size("sophisticatedcore:number_of_inventory_slots");
        let upgrades = size("sophisticatedcore:number_of_upgrade_slots");
        let columns = size("sophisticatedbackpacks:columns_taken");
        let tab = component_int(components, "sophisticatedcore:open_tab_id");
        let sort = size("sophisticatedcore:sort_by");
        let uuid = component_uuid(components);
        if let Some(Menu::Equipment(state)) = self.mod_menu_mut() {
            state.set_backpack_item_layout(&item, inventory, upgrades, columns);
            state.set_backpack_preferences(tab, sort);
            if let Some(uuid) = uuid {
                if let Err(error) = state.set_backpack_contents_uuid(uuid) {
                    log::debug!("Nested backpack contents context: {error}");
                }
            }
        }
    }

    /// Supplies Tom's terminals with the real item registry (runtime id and registry name).
    /// Description ids and creative order come from the horizon_sync item metadata when present.
    pub(super) fn sync_toms_sort_context(&mut self) {
        let generation = self
            .remote
            .as_ref()
            .map_or(0, |remote| remote.server_sync.meta_generation());
        if !matches!(self.mod_menu(), Some(Menu::StorageMenu(state)) if state.wants_toms_sort_metadata(generation))
        {
            return;
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let Some(ids) = remote.builtin.get("minecraft:item") else {
            return;
        };
        let items = ids
            .names
            .iter()
            .enumerate()
            .filter(|(_, name)| !name.is_empty())
            .filter_map(|(id, name)| {
                let meta = remote.server_sync.item_meta(name);
                let description = meta
                    .map(|meta| meta.description_id.clone())
                    .filter(|description| !description.is_empty());
                let order = meta.and_then(|meta| meta.creative_order);
                Some((i32::try_from(id).ok()?, name.clone(), description, order))
            })
            .collect::<Vec<_>>();
        if let Some(Menu::StorageMenu(state)) = self.mod_menu_mut() {
            state.set_toms_sort_metadata(items);
            state.set_toms_sort_generation(generation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backpack_entry(slot: Tag, id: &str) -> Tag {
        Tag::compound([("Slot", slot), ("id", Tag::String(id.into()))])
    }

    fn contents_with_items(items: Vec<Tag>) -> Tag {
        Tag::compound([("inventory", Tag::compound([("Items", Tag::List(items))]))])
    }

    fn entry_id(entry: Option<&Tag>) -> Option<String> {
        match entry?.get("id")? {
            Tag::String(id) => Some(id.to_string_lossy()),
            _ => None,
        }
    }

    #[test]
    fn nested_entry_picks_the_item_whose_slot_matches_and_ignores_others() {
        let contents = contents_with_items(vec![
            backpack_entry(Tag::Int(3), "sophisticatedbackpacks:backpack"),
            backpack_entry(Tag::Int(5), "sophisticatedbackpacks:iron_backpack"),
            backpack_entry(Tag::Int(7), "sophisticatedbackpacks:gold_backpack"),
        ]);
        assert_eq!(
            entry_id(nested_entry(&contents, 5)),
            Some("sophisticatedbackpacks:iron_backpack".into())
        );
        assert_eq!(
            entry_id(nested_entry(&contents, 3)),
            Some("sophisticatedbackpacks:backpack".into())
        );
        assert_eq!(
            entry_id(nested_entry(&contents, 7)),
            Some("sophisticatedbackpacks:gold_backpack".into())
        );
    }

    #[test]
    fn nested_entry_is_none_when_no_item_has_the_requested_slot() {
        let contents = contents_with_items(vec![
            backpack_entry(Tag::Int(3), "a:a"),
            backpack_entry(Tag::Int(5), "b:b"),
        ]);
        assert!(nested_entry(&contents, 4).is_none());
        assert!(nested_entry(&contents, 0).is_none());
        assert!(nested_entry(&contents_with_items(Vec::new()), 3).is_none());
    }

    #[test]
    fn nested_entry_accepts_byte_slots_and_rejects_negative_or_untyped_slots() {
        let contents = contents_with_items(vec![
            backpack_entry(Tag::Byte(-1), "negative:byte"),
            backpack_entry(Tag::Int(-1), "negative:int"),
            backpack_entry(Tag::String("2".into()), "string:slot"),
            backpack_entry(Tag::Byte(2), "byte:slot"),
        ]);
        assert_eq!(
            entry_id(nested_entry(&contents, 2)),
            Some("byte:slot".into())
        );
        assert!(nested_entry(&contents, usize::MAX).is_none());
    }

    #[test]
    fn nested_entry_is_none_for_missing_inventory_or_malformed_items() {
        assert!(nested_entry(&Tag::compound([("settings", Tag::Int(1))]), 0).is_none());
        assert!(nested_entry(&Tag::compound([("inventory", Tag::compound([("x", Tag::Int(1))]))]), 0).is_none());
        let not_a_list = Tag::compound([(
            "inventory",
            Tag::compound([("Items", Tag::IntArray(vec![0]))]),
        )]);
        assert!(nested_entry(&not_a_list, 0).is_none());
        let entry_without_slot = contents_with_items(vec![Tag::compound([("id", Tag::String("a:a".into()))])]);
        assert!(nested_entry(&entry_without_slot, 0).is_none());
    }

    #[test]
    fn storage_uuid_decodes_four_ints_into_a_big_endian_u128() {
        let components = Tag::compound([(
            "sophisticatedcore:storage_uuid",
            Tag::IntArray(vec![1, 2, 3, 4]),
        )]);
        assert_eq!(
            component_uuid(Some(&components)),
            Some((1u128 << 96) | (2u128 << 64) | (3u128 << 32) | 4)
        );
        let negative = Tag::compound([(
            "sophisticatedcore:storage_uuid",
            Tag::IntArray(vec![-1, i32::MIN, 0, -2]),
        )]);
        assert_eq!(
            component_uuid(Some(&negative)),
            Some((0xFFFF_FFFFu128 << 96) | (0x8000_0000u128 << 64) | 0xFFFF_FFFEu128)
        );
    }

    #[test]
    fn storage_uuid_rejects_wrong_lengths_types_and_missing_components() {
        for parts in [vec![], vec![1], vec![1, 2, 3], vec![1, 2, 3, 4, 5]] {
            let components = Tag::compound([(
                "sophisticatedcore:storage_uuid",
                Tag::IntArray(parts),
            )]);
            assert_eq!(component_uuid(Some(&components)), None);
        }
        let long_array = Tag::compound([(
            "sophisticatedcore:storage_uuid",
            Tag::LongArray(vec![1, 2]),
        )]);
        assert_eq!(component_uuid(Some(&long_array)), None);
        let other_key = Tag::compound([("other:uuid", Tag::IntArray(vec![1, 2, 3, 4]))]);
        assert_eq!(component_uuid(Some(&other_key)), None);
        assert_eq!(component_uuid(None), None);
    }

    #[test]
    fn component_int_reads_only_int_components() {
        let components = Tag::compound([
            ("sophisticatedcore:sort_by", Tag::Int(2)),
            ("sophisticatedcore:open_tab_id", Tag::Byte(1)),
        ]);
        assert_eq!(
            component_int(Some(&components), "sophisticatedcore:sort_by"),
            Some(2)
        );
        assert_eq!(
            component_int(Some(&components), "sophisticatedcore:open_tab_id"),
            None
        );
        assert_eq!(component_int(Some(&components), "missing:key"), None);
        assert_eq!(component_int(None, "sophisticatedcore:sort_by"), None);
    }
}
