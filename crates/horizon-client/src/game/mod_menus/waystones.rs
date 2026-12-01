//! Shared Waystones 21.1.46 destination selection menu.

use super::ae2::Click;
use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    scoreboard::{comp_text, tag_to_json},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::decode_slot_767,
};
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

pub(super) const IDS: [&str; 8] = [
    "waystones:waystone_selection",
    "waystones:warp_scroll_selection",
    "waystones:portal_scroll_selection",
    "waystones:warp_stone_selection",
    "waystones:portstone_selection",
    "waystones:inventory_selection",
    "waystones:admin_selection",
    "waystones:sharestone_selection",
];
pub(super) const EDIT_ID: &str = "waystones:waystone";
pub(super) const MODIFIERS_ID: &str = "waystones:waystone_modifiers";
pub(super) const SIZE: (f32, f32) = (242.0, 196.0);
pub(super) const EDIT_SIZE: (f32, f32) = (176.0, 210.0);
pub(super) const MODIFIERS_SIZE: (f32, f32) = (176.0, 186.0);
pub(super) const MODIFIER_SLOTS: usize = 5;
const MODIFIER_POS: [(f32, f32); MODIFIER_SLOTS] = [
    (80.0, 45.0),
    (80.0, 17.0),
    (108.0, 45.0),
    (80.0, 73.0),
    (52.0, 45.0),
];
const SEARCH: [f32; 4] = [8.0, 23.0, 226.0, 16.0];
const ROWS: usize = 6;
const ROW_TOP: f32 = 46.0;
const ROW_HEIGHT: f32 = 20.0;
const PREV: [f32; 4] = [194.0, 174.0, 18.0, 15.0];
const NEXT: [f32; 4] = [216.0, 174.0, 18.0, 15.0];
const EDIT_NAME: [f32; 4] = [13.0, 60.0, 150.0, 19.0];
const EDIT_VISIBILITY: [f32; 4] = [13.0, 86.0, 150.0, 18.0];
const EDIT_SAVE: [f32; 4] = [13.0, 112.0, 72.0, 18.0];
const EDIT_MODIFIERS: [f32; 4] = [91.0, 112.0, 72.0, 18.0];

pub(super) fn is_menu(id: &str) -> bool {
    IDS.contains(&id) || id == EDIT_ID || id == MODIFIERS_ID
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KindMode {
    Selector,
    Edit,
    Modifiers,
}

pub(super) const KNOWN_WAYSTONES_CHANNEL: &str = "waystones:known_waystones";
pub(super) const UPDATE_WAYSTONE_CHANNEL: &str = "waystones:update_waystone";
pub(super) const WAYSTONE_REMOVED_CHANNEL: &str = "waystones:waystone_removed";
pub(super) const WAYSTONE_GROUPS_CHANNEL: &str = "waystones:waystone_groups";
pub(super) const SORTING_INDEX_CHANNEL: &str = "waystones:sorting_index";
pub(super) const PLAYER_COOLDOWNS_CHANNEL: &str = "waystones:player_waystone_cooldowns";
pub(super) const SET_PREFERENCES_CHANNEL: &str = "waystones:clientbound_set_preferences";
pub(super) const SYNC_CONFIG_CHANNEL: &str = "waystones:sync_config";

#[derive(Clone, Debug)]
struct Destination {
    id: u128,
    name: String,
    visibility: i32,
    hidden: bool,
    return_portal: bool,
}

impl Destination {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let id = reader.uuid()?;
        let kind = reader.string(32767)?;
        let name = read_name(reader)?;
        let visibility = reader.varint()?; // WaystoneVisibility.
        reader.string(250)?; // Dimension.
        reader.i64()?; // BlockPos.
        reader.varint()?; // WaystoneOrigin.
        let name = if reader.bool()? {
            read_name(reader)?
        } else {
            name
        };
        let groups = reader.count(reader.remaining())?;
        for _ in 0..groups {
            reader.string(32767)?;
        }
        let hidden = reader.bool()?;
        let return_portal = matches!(
            kind.as_str(),
            "waystones:warp_portal" | "waystones:fleeting_memorial"
        );
        Ok(Self {
            id,
            name,
            visibility,
            hidden,
            return_portal,
        })
    }
}

fn read_name(reader: &mut Reader<'_>) -> Result<String> {
    Ok(comp_text(&tag_to_json(&reader.nbt()?))
        .resolve_legacy()
        .plain())
}

pub(super) struct State {
    mode: KindMode,
    source: Option<Destination>,
    target_kind: Option<String>,
    destinations: Vec<Destination>,
    offset: usize,
    search: String,
    focused: bool,
    edit_pos_raw: i64,
    edit_pos: Option<[i32; 3]>,
    edit_uuid: u128,
    edit_name: String,
    edit_visibility: i32,
    visibility_options: Vec<i32>,
    modifier_count: i32,
    error_msg: Option<String>,
    group_count: usize,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Result<Self> {
        if id == EDIT_ID {
            return Self::decode_edit(extra);
        }
        if id == MODIFIERS_ID {
            return Ok(Self::new_modifiers());
        }
        Self::decode(extra)
    }

    pub(super) fn new_modifiers() -> Self {
        Self {
            mode: KindMode::Modifiers,
            source: None,
            target_kind: None,
            destinations: Vec::new(),
            offset: 0,
            search: String::new(),
            focused: false,
            edit_pos_raw: 0,
            edit_pos: None,
            edit_uuid: 0,
            edit_name: String::new(),
            edit_visibility: 0,
            visibility_options: Vec::new(),
            modifier_count: 0,
            error_msg: None,
            group_count: 0,
        }
    }

    pub(super) fn decode_edit(extra: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(extra);
        let edit_pos_raw = reader.i64()?;
        let edit_pos = Some(unpack_block_pos(edit_pos_raw));
        let dest = Destination::read(&mut reader)?;
        let modifier_count = reader.i32()?;
        let error_msg = reader.bool()?.then(|| read_name(&mut reader)).transpose()?;
        let opt_count = reader.count(reader.remaining())?;
        let mut visibility_options = Vec::with_capacity(opt_count);
        for _ in 0..opt_count {
            visibility_options.push(reader.varint()?);
        }
        if reader.remaining() != 0 {
            return Err(Error::new("trailing Waystones edit data"));
        }
        Ok(Self {
            mode: KindMode::Edit,
            source: None,
            target_kind: None,
            destinations: Vec::new(),
            offset: 0,
            search: String::new(),
            focused: error_msg.is_none(),
            edit_pos_raw,
            edit_pos,
            edit_uuid: dest.id,
            edit_name: dest.name,
            edit_visibility: dest.visibility,
            visibility_options,
            modifier_count,
            error_msg,
            group_count: 0,
        })
    }

    pub(super) fn decode(extra: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(extra);
        let source = reader
            .bool()?
            .then(|| Destination::read(&mut reader))
            .transpose()?;
        let count = reader.count(reader.remaining())?;
        let mut destinations = Vec::new();
        for _ in 0..count {
            let destination = Destination::read(&mut reader)?;
            if !destination.hidden {
                destinations.push(destination);
            }
        }
        destinations.sort_by_key(|destination| !destination.return_portal);
        decode_slot_767(&mut reader)?; // Warp item. The server checks requirements and charges the cost.
        let target_kind = reader.bool()?.then(|| reader.string(32767)).transpose()?;
        if reader.remaining() != 0 {
            return Err(Error::new("trailing Waystones selection data"));
        }
        Ok(Self {
            mode: KindMode::Selector,
            source,
            target_kind,
            destinations,
            offset: 0,
            search: String::new(),
            focused: false,
            edit_pos_raw: 0,
            edit_pos: None,
            edit_uuid: 0,
            edit_name: String::new(),
            edit_visibility: 0,
            visibility_options: Vec::new(),
            modifier_count: 0,
            error_msg: None,
            group_count: 0,
        })
    }

    pub(super) fn slot_count(&self) -> usize {
        if self.mode == KindMode::Modifiers {
            MODIFIER_SLOTS
        } else {
            0
        }
    }

    pub(super) fn hides_inventory(&self) -> bool {
        self.mode != KindMode::Modifiers
    }

    pub(super) fn size(&self) -> (f32, f32) {
        match self.mode {
            KindMode::Selector => SIZE,
            KindMode::Edit => EDIT_SIZE,
            KindMode::Modifiers => MODIFIERS_SIZE,
        }
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        if self.mode != KindMode::Modifiers {
            return None;
        }
        if wire < MODIFIER_SLOTS {
            Some(300 + wire)
        } else {
            let p = wire - MODIFIER_SLOTS;
            match p {
                0..27 => Some(9 + p),
                27..36 => Some(p - 27),
                _ => None,
            }
        }
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if self.mode != KindMode::Modifiers {
            return None;
        }
        if let Some(own) = slot.checked_sub(300) {
            return MODIFIER_POS.get(own).copied();
        }
        match slot {
            0..=8 => Some((8.0 + slot as f32 * 18.0, 162.0)),
            9..=35 => {
                let idx = slot - 9;
                Some((
                    8.0 + (idx % 9) as f32 * 18.0,
                    104.0 + (idx / 9) as f32 * 18.0,
                ))
            }
            _ => None,
        }
    }

    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            KNOWN_WAYSTONES_CHANNEL => {
                let _kind = r.string(32767)?;
                let count =
                    usize::try_from(r.i16()?).map_err(|_| Error::new("negative waystone count"))?;
                for _ in 0..count {
                    let _ = Destination::read(&mut r)?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing known_waystones bytes"));
                }
                Ok(true)
            }
            UPDATE_WAYSTONE_CHANNEL => {
                let updated = Destination::read(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing update_waystone bytes"));
                }
                if self
                    .source
                    .as_ref()
                    .is_some_and(|source| source.id == updated.id)
                {
                    self.source = Some(updated.clone());
                }
                if updated.hidden {
                    self.destinations.retain(|d| d.id != updated.id);
                } else if let Some(existing) =
                    self.destinations.iter_mut().find(|d| d.id == updated.id)
                {
                    *existing = updated;
                    self.destinations
                        .sort_by_key(|destination| !destination.return_portal);
                }
                self.offset = self.offset.min(self.max_offset());
                Ok(true)
            }
            WAYSTONE_REMOVED_CHANNEL => {
                let _kind = r.string(32767)?;
                let id = r.uuid()?;
                let _destroyed = r.bool()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing waystone_removed bytes"));
                }
                self.destinations.retain(|d| d.id != id);
                self.offset = self.offset.min(self.max_offset());
                Ok(true)
            }
            WAYSTONE_GROUPS_CHANNEL => {
                let count = usize::try_from(r.i16()?)
                    .map_err(|_| Error::new("negative waystone group count"))?;
                for _ in 0..count {
                    let _id = r.string(32767)?;
                    let _name = r.nbt()?;
                    let _icon = r.string(32767)?;
                    let _color = r.i32()?;
                    let _inbuilt = r.bool()?;
                    let _hidden = r.bool()?;
                    let _sort = r.i32()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing waystone_groups bytes"));
                }
                self.group_count = count;
                Ok(true)
            }
            SORTING_INDEX_CHANNEL => {
                let count = usize::try_from(r.i16()?)
                    .map_err(|_| Error::new("negative sorting_index count"))?;
                for _ in 0..count {
                    let _ = r.uuid()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing sorting_index bytes"));
                }
                Ok(true)
            }
            PLAYER_COOLDOWNS_CHANNEL => {
                let count = usize::from(r.u8()?);
                for _ in 0..count {
                    let _kind = r.string(32767)?;
                    let _until = r.i64()?;
                }
                if r.remaining() != 0 {
                    return Err(Error::new("trailing player_waystone_cooldowns bytes"));
                }
                Ok(true)
            }
            SET_PREFERENCES_CHANNEL => {
                let _mode = r.varint()?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing clientbound_set_preferences bytes"));
                }
                Ok(true)
            }
            SYNC_CONFIG_CHANNEL => {
                let _ = r.rest();
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn matching(&self) -> impl Iterator<Item = &Destination> {
        let search = self.search.to_lowercase();
        self.destinations.iter().filter(move |destination| {
            search.is_empty()
                || destination.return_portal
                || destination.name.to_lowercase().contains(&search)
        })
    }

    fn visible(&self) -> impl Iterator<Item = &Destination> {
        self.matching().skip(self.offset).take(ROWS)
    }

    fn enabled(&self, id: u128) -> bool {
        self.source.as_ref().is_none_or(|source| source.id != id)
    }

    fn max_offset(&self) -> usize {
        self.matching().count().saturating_sub(ROWS)
    }

    fn scroll(&mut self, rows: i32) {
        self.offset = self
            .offset
            .saturating_add_signed(rows as isize)
            .min(self.max_offset());
    }

    pub(super) fn wheel(&mut self, point: (f32, f32), delta: f32) -> bool {
        if self.mode != KindMode::Selector || !contains([0.0, 0.0, SIZE.0, SIZE.1], point) {
            return false;
        }
        self.scroll(-delta.signum() as i32);
        true
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    pub(super) fn push_search(&mut self, text: &str) {
        if self.mode == KindMode::Edit {
            let remaining = 128_usize.saturating_sub(self.edit_name.chars().count());
            self.edit_name.extend(
                text.chars()
                    .filter(|character| !character.is_control())
                    .take(remaining),
            );
            return;
        }
        let remaining = 64_usize.saturating_sub(self.search.chars().count());
        self.search.extend(
            text.chars()
                .filter(|character| !character.is_control())
                .take(remaining),
        );
        self.offset = 0;
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        if self.mode == KindMode::Edit {
            match key {
                KeyCode::Backspace => {
                    self.edit_name.pop();
                }
                KeyCode::Enter => self.focused = false,
                KeyCode::Escape => {
                    self.focused = false;
                    return false;
                }
                _ => return false,
            }
            return true;
        }
        match key {
            KeyCode::Backspace => {
                self.search.pop();
                self.offset = 0;
            }
            KeyCode::Enter => self.focused = false,
            KeyCode::Escape => {
                self.focused = false;
                return false;
            }
            _ => return false,
        }
        true
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if self.mode == KindMode::Modifiers {
            return Click::Ignored;
        }
        if self.mode == KindMode::Edit {
            if button != 0 {
                return Click::Consumed;
            }
            self.focused = contains(EDIT_NAME, point) && self.error_msg.is_none();
            if contains(EDIT_VISIBILITY, point) && !self.visibility_options.is_empty() {
                let idx = self
                    .visibility_options
                    .iter()
                    .position(|&v| v == self.edit_visibility)
                    .map_or(0, |i| (i + 1) % self.visibility_options.len());
                self.edit_visibility = self.visibility_options[idx];
                return Click::Consumed;
            }
            if contains(EDIT_SAVE, point) && self.error_msg.is_none() {
                let mut w = Writer::new();
                w.uuid(self.edit_uuid);
                w.string(&self.edit_name);
                w.varint(self.edit_visibility);
                return Click::Send("waystones:edit_waystone", w.data);
            }
            if contains(EDIT_MODIFIERS, point) {
                let mut w = Writer::new();
                w.i64(self.edit_pos_raw);
                return Click::Send("waystones:request_manage_waystone_modifiers", w.data);
            }
            return Click::Consumed;
        }
        if button != 0 {
            return Click::Consumed;
        }
        self.focused = contains(SEARCH, point);
        if contains(PREV, point) {
            self.scroll(-(ROWS as i32));
        } else if contains(NEXT, point) {
            self.scroll(ROWS as i32);
        } else if let Some((_, destination)) = self
            .visible()
            .enumerate()
            .find(|(index, _)| contains(row(*index), point))
            && self.enabled(destination.id)
        {
            let mut packet = Writer::new();
            packet.uuid(destination.id);
            return Click::Send("waystones:select_waystone", packet.data);
        }
        Click::Consumed
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "mode": format!("{:?}", self.mode),
            "source": self.source.as_ref().map(|source| &source.name),
            "target_kind": self.target_kind,
            "visible_destinations": self.visible().map(|destination| &destination.name).collect::<Vec<_>>(),
            "search": self.search,
            "offset": self.offset,
            "edit_name": self.edit_name,
            "edit_pos": self.edit_pos,
            "modifier_count": self.modifier_count,
            "groups": self.group_count,
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let node = |id, kind, label, [x, y, w, h]: [f32; 4], enabled| Node {
            id,
            kind,
            label: Some(label),
            rect: [ox + x, oy + y, w, h],
            enabled,
        };
        if self.mode == KindMode::Modifiers {
            return Vec::new();
        }
        if self.mode == KindMode::Edit {
            return vec![
                node(
                    "waystones-edit-name".into(),
                    Kind::Field,
                    "Name".into(),
                    EDIT_NAME,
                    self.error_msg.is_none(),
                ),
                node(
                    "waystones-edit-visibility".into(),
                    Kind::Button,
                    format!("Visibility ({})", self.edit_visibility),
                    EDIT_VISIBILITY,
                    !self.visibility_options.is_empty(),
                ),
                node(
                    "waystones-edit-save".into(),
                    Kind::Button,
                    "Save".into(),
                    EDIT_SAVE,
                    self.error_msg.is_none(),
                ),
                node(
                    "waystones-edit-modifiers".into(),
                    Kind::Button,
                    "Modifiers".into(),
                    EDIT_MODIFIERS,
                    true,
                ),
            ];
        }
        let mut nodes = vec![node(
            "waystones-search".into(),
            Kind::Field,
            "Search".into(),
            SEARCH,
            true,
        )];
        for (index, destination) in self.visible().enumerate() {
            nodes.push(node(
                format!("waystones-destination-{:032x}", destination.id),
                Kind::Row,
                destination.name.clone(),
                row(index),
                self.enabled(destination.id),
            ));
        }
        if self.max_offset() > 0 {
            nodes.push(node(
                "waystones-previous".into(),
                Kind::Button,
                "Previous destinations".into(),
                PREV,
                self.offset > 0,
            ));
            nodes.push(node(
                "waystones-next".into(),
                Kind::Button,
                "Next destinations".into(),
                NEXT,
                self.offset < self.max_offset(),
            ));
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
    ) {
        let (w, h) = self.size();
        recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        let point = (cursor.0 - ox, cursor.1 - oy);
        let text = |batch: &mut HudBatch, label: &str, [x, y, w, h]: [f32; 4], color| {
            let mut label: String = label.chars().take(64).collect();
            while HudBatch::text_width(atlas, &label) > w - 8.0 {
                label.pop();
            }
            batch.text(
                atlas,
                &label,
                ox + x + 4.0,
                oy + y + (h - 8.0) / 2.0,
                color,
                false,
            );
        };
        let button = |batch: &mut HudBatch, rect @ [x, y, w, h]: [f32; 4], label: &str, enabled| {
            let background = if enabled && contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], background);
            let color = if enabled { 0xff202020 } else { 0xff505050 };
            text(batch, label, rect, color);
        };
        if self.mode == KindMode::Modifiers {
            let heading = if title.is_empty() {
                "Waystone Modifiers"
            } else {
                title
            };
            text(batch, heading, [6.0, 5.0, w - 12.0, 12.0], 0xff404040);
            return;
        }
        if self.mode == KindMode::Edit {
            let heading = if title.is_empty() {
                "Edit Waystone"
            } else {
                title
            };
            text(batch, heading, [8.0, 44.0, w - 16.0, 12.0], 0xff404040);
            let [nx, ny, nw, nh] = EDIT_NAME;
            recessed_panel(
                batch,
                atlas,
                [ox + nx, oy + ny, nw, nh],
                if self.focused { 0xff373737 } else { 0xff242424 },
            );
            text(batch, &self.edit_name, EDIT_NAME, 0xffeeeeee);
            button(
                batch,
                EDIT_VISIBILITY,
                &format!("Visibility: {}", self.edit_visibility),
                !self.visibility_options.is_empty(),
            );
            button(batch, EDIT_SAVE, "Save", self.error_msg.is_none());
            button(batch, EDIT_MODIFIERS, "Modifiers", true);
            if let Some(err) = &self.error_msg {
                text(batch, err, [8.0, 136.0, w - 16.0, 12.0], 0xffaa2020);
            }
            return;
        }
        let fallback_title;
        let title = if title.is_empty() {
            fallback_title = translate(
                "container.waystones.waystone_selection",
                "Select your destination",
            );
            &fallback_title
        } else {
            title
        };
        text(batch, title, [4.0, 4.0, 234.0, 14.0], 0xff404040);
        let [x, y, w, h] = SEARCH;
        recessed_panel(
            batch,
            atlas,
            [ox + x, oy + y, w, h],
            if self.focused { 0xff373737 } else { 0xff242424 },
        );
        let search_hint;
        let query = if self.search.is_empty() {
            search_hint = translate("gui.search", "Search");
            &search_hint
        } else {
            &self.search
        };
        text(batch, query, SEARCH, 0xffeeeeee);
        let mut rows = self.visible().enumerate().peekable();
        if rows.peek().is_none() {
            let message = if self.search.is_empty()
                && self
                    .target_kind
                    .as_ref()
                    .is_some_and(|kind| kind.ends_with("_sharestone"))
            {
                translate(
                    "gui.waystones.waystone_selection.no_sharestones_available",
                    "No matching sharestones",
                )
            } else {
                "No destinations".into()
            };
            text(batch, &message, row(0), 0xff404040);
        }
        for (index, destination) in rows {
            button(
                batch,
                row(index),
                &destination.name,
                self.enabled(destination.id),
            );
        }
        let max = self.max_offset();
        if max > 0 {
            button(batch, PREV, "<", self.offset > 0);
            button(batch, NEXT, ">", self.offset < max);
        }
    }
}

fn row(index: usize) -> [f32; 4] {
    [
        8.0,
        ROW_TOP + index as f32 * ROW_HEIGHT,
        226.0,
        ROW_HEIGHT - 2.0,
    ]
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    if id == EDIT_ID {
        Some(tests::fixture_edit())
    } else if id == MODIFIERS_ID {
        Some(Vec::new())
    } else if IDS.contains(&id) {
        let mut extra = Writer::new();
        extra.bool(false);
        extra.varint(0);
        extra.varint(0);
        extra.bool(false);
        Some(extra.data)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;
    use horizon_world::nbt::Tag;

    fn fixture_destination(
        out: &mut Writer,
        id: u128,
        name: &str,
        alias: Option<&str>,
        hidden: bool,
    ) {
        out.uuid(id);
        out.string("waystones:waystone");
        out.nbt(&Tag::String(name.into()));
        out.varint(1); // Visibility.
        out.string("minecraft:overworld");
        out.i64(0); // Position.
        out.varint(0); // Origin.
        out.bool(alias.is_some());
        if let Some(alias) = alias {
            out.nbt(&Tag::String(alias.into()));
        }
        out.varint(1);
        out.string("waystones:test_group");
        out.bool(hidden);
    }

    #[test]
    fn pinned_selectors_open_one_layout_and_send_only_the_destination_uuid() {
        let mut data = Writer::new();
        data.bool(true);
        fixture_destination(&mut data, 1, "Home", None, false);
        data.varint(3);
        fixture_destination(&mut data, 1, "Home", None, false);
        fixture_destination(&mut data, 2, "Tower", Some("Lookout"), false);
        fixture_destination(&mut data, 3, "Hidden", None, true);
        for value in [1, 4, 1, 0, 3, 42] {
            data.varint(value); // A nonempty 1.21.1 warp item with a damage component.
        }
        data.bool(true);
        data.string("waystones:blue_sharestone");
        for (index, id) in IDS.into_iter().enumerate() {
            let mut advanced = Writer::new();
            advanced.varint(5);
            advanced.varint(87 + index as i32);
            advanced.nbt(&Tag::String("Waystones".into()));
            advanced.byte_array(&data.data);
            let (packet, extra) = super::super::advanced_open(&advanced.data).unwrap();
            assert_eq!(packet.container, 5);
            assert_eq!(packet.menu, 87 + index as i32);
            let mut menu = super::super::Menu::open(id, None, extra, None).unwrap();
            assert_eq!(menu.slot_count(), 0);
            assert_eq!(menu.incoming_slot(id, 0), None);
            assert_eq!(menu.outgoing_slot(id, 0), None);
            let super::super::Menu::Waystones(state) = &mut menu else {
                panic!("expected a Waystones selector");
            };
            assert_eq!(
                state.target_kind.as_deref(),
                Some("waystones:blue_sharestone")
            );
            let rows = state.nodes((0.0, 0.0));
            assert_eq!(rows[1].label.as_deref(), Some("Home"));
            assert!(!rows[1].enabled);
            assert_eq!(rows[2].label.as_deref(), Some("Lookout"));
            assert!(matches!(
                state.click((10.0, ROW_TOP + 5.0), 0),
                Click::Consumed
            ));
            assert!(matches!(
                state.click((10.0, ROW_TOP + 5.0 + ROW_HEIGHT), 1),
                Click::Consumed
            ));
            let Click::Send(channel, bytes) = state.click((10.0, ROW_TOP + 5.0 + ROW_HEIGHT), 0)
            else {
                panic!("expected a destination selection");
            };
            assert_eq!(channel, "waystones:select_waystone");
            assert_eq!(bytes, 2_u128.to_be_bytes());
            state.click((10.0, 27.0), 0);
            state.push_search("LOOK");
            assert_eq!(state.visible().next().unwrap().id, 2);
            assert_eq!(state.visible().count(), 1);
        }
        for end in 0..data.data.len() {
            assert!(State::decode(&data.data[..end]).is_err());
        }
        data.bool(false);
        assert!(State::decode(&data.data).is_err());
    }

    #[test]
    fn scrolling_keeps_later_destinations_reachable() {
        let mut data = Writer::new();
        data.bool(false);
        data.varint(9);
        for id in 1..=9 {
            fixture_destination(&mut data, id, &format!("Waystone {id}"), None, false);
        }
        data.varint(0); // Empty warp item.
        data.bool(false); // No target kind.
        let mut state = State::decode(&data.data).unwrap();
        assert_eq!(state.visible().last().unwrap().id, ROWS as u128);
        state.scroll(100);
        assert_eq!(state.visible().last().unwrap().id, 9);
        state.scroll(-100);
        assert_eq!(state.visible().next().unwrap().id, 1);
    }

    pub(super) fn fixture_edit() -> Vec<u8> {
        let mut edit_extra = Writer::new();
        edit_extra.i64(pack_block_pos([12, 70, -8]));
        fixture_destination(&mut edit_extra, 0xABCD, "Spawn", None, false);
        edit_extra.i32(2);
        edit_extra.bool(false);
        edit_extra.varint(2);
        edit_extra.varint(0);
        edit_extra.varint(2);
        edit_extra.data
    }

    #[test]
    fn edit_modifiers_and_waystones_s2c_c2s_codecs() {
        let mut edit = State::open(EDIT_ID, &fixture_edit()).unwrap();
        assert_eq!(edit.mode, KindMode::Edit);
        assert!(edit.hides_inventory());
        assert_eq!(edit.slot_count(), 0);
        edit.push_search("Town");
        let Click::Send(ch, bytes) = edit.click((EDIT_SAVE[0] + 2.0, EDIT_SAVE[1] + 2.0), 0) else {
            panic!("expected edit_waystone send");
        };
        assert_eq!(ch, "waystones:edit_waystone");
        assert!(!bytes.is_empty());

        let Click::Send(ch2, _) = edit.click((EDIT_MODIFIERS[0] + 2.0, EDIT_MODIFIERS[1] + 2.0), 0)
        else {
            panic!("expected manage_waystone_modifiers");
        };
        assert_eq!(ch2, "waystones:request_manage_waystone_modifiers");

        // S->C waystones channels
        let mut groups = Writer::new();
        groups.i16(1);
        groups.string("g1");
        groups.nbt(&Tag::String("Global".into()));
        groups.string("waystones:waystone");
        groups.i32(0xffffff);
        groups.bool(true);
        groups.bool(false);
        groups.i32(0);
        assert!(edit.payload(WAYSTONE_GROUPS_CHANNEL, &groups.data).unwrap());
        assert_eq!(edit.group_count, 1);

        let mut sort_pkt = Writer::new();
        sort_pkt.i16(1);
        sort_pkt.uuid(0xABCD);
        assert!(edit.payload(SORTING_INDEX_CHANNEL, &sort_pkt.data).unwrap());

        let mut cd = Writer::new();
        cd.u8(1);
        cd.string("waystones:warp_stone");
        cd.i64(1000);
        assert!(edit.payload(PLAYER_COOLDOWNS_CHANNEL, &cd.data).unwrap());

        let mut pref = Writer::new();
        pref.varint(1);
        assert!(edit.payload(SET_PREFERENCES_CHANNEL, &pref.data).unwrap());

        // Trailing rejection
        assert!(edit.payload(SORTING_INDEX_CHANNEL, &[0, 0, 1]).is_err());

        // Modifiers menu slots
        let mods = super::super::Menu::open(MODIFIERS_ID, None, &[], None).unwrap();
        assert_eq!(mods.slot_count(), MODIFIER_SLOTS);
        assert!(!mods.hides_inventory());
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 0), Some(300));
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 5), Some(9));
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 40), Some(8));
    }
}
