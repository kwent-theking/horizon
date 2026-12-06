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
    buf::{Reader, Writer, pack_block_pos, unpack_block_pos},
    item::decode_slot_767,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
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
pub(super) const MODIFIERS_SIZE: (f32, f32) = (176.0, 196.0);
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
pub(super) const EDIT_WAYSTONE_CHANNEL: &str = "waystones:edit_waystone";
pub(super) const MANAGE_MODIFIERS_CHANNEL: &str = "waystones:request_manage_waystone_modifiers";
pub(super) const SYNC_CONFIG_CHANNEL: &str = "waystones:sync_config";

#[derive(Clone, Debug)]
struct Destination {
    id: u128,
    kind: String,
    name: String,
    dimension: String,
    position: [i32; 3],
    groups: Vec<String>,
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
        let dimension = reader.string(250)?;
        let position = unpack_block_pos(reader.i64()?);
        reader.varint()?; // WaystoneOrigin.
        let name = if reader.bool()? {
            read_name(reader)?
        } else {
            name
        };
        let count = reader.count(1024)?;
        let mut groups = Vec::with_capacity(count);
        for _ in 0..count {
            groups.push(reader.string(32767)?);
        }
        let hidden = reader.bool()?;
        let return_portal = matches!(
            kind.as_str(),
            "waystones:warp_portal" | "waystones:fleeting_memorial"
        );
        Ok(Self {
            id,
            kind,
            name,
            dimension,
            position,
            groups,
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

#[derive(Clone, Default)]
pub(in crate::game) struct Globals {
    sorting: Vec<u128>,
    sort_mode: i32,
    cooldowns: BTreeMap<String, i64>,
    known: BTreeMap<String, Vec<Destination>>,
    groups: Vec<Group>,
    config: Vec<u8>,
}
#[derive(Clone)]
struct Group {
    id: String,
    name: String,
    icon: String,
    color: i32,
    inbuilt: bool,
    hidden: bool,
    sort: i32,
}
impl Globals {
    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            KNOWN_WAYSTONES_CHANNEL => {
                let kind = r.string(32767)?;
                let count = positive_short(&mut r)?;
                let mut destinations = Vec::with_capacity(count.min(256));
                for _ in 0..count {
                    destinations.push(Destination::read(&mut r)?);
                }
                end(&r)?;
                self.known.insert(kind, destinations);
            }
            SORTING_INDEX_CHANNEL => {
                let count = positive_short(&mut r)?;
                let mut sorting = Vec::with_capacity(count.min(256));
                for _ in 0..count {
                    sorting.push(r.uuid()?);
                }
                end(&r)?;
                self.sorting = sorting;
            }
            PLAYER_COOLDOWNS_CHANNEL => {
                let count = r.u8()?;
                if count > 127 {
                    return Err(Error::new("invalid signed cooldown count"));
                }
                let mut cooldowns = BTreeMap::new();
                for _ in 0..count {
                    cooldowns.insert(r.string(32767)?, r.i64()?);
                }
                end(&r)?;
                self.cooldowns = cooldowns;
            }
            SET_PREFERENCES_CHANNEL => {
                let mode = r.varint()?;
                if !(0..=2).contains(&mode) {
                    return Err(Error::new("invalid Waystones sort mode"));
                }
                end(&r)?;
                self.sort_mode = mode;
            }
            WAYSTONE_GROUPS_CHANNEL => {
                let count = positive_short(&mut r)?;
                let mut groups = Vec::with_capacity(count.min(256));
                for _ in 0..count {
                    groups.push(Group {
                        id: r.string(32767)?,
                        name: read_name(&mut r)?,
                        icon: r.string(32767)?,
                        color: r.i32()?,
                        inbuilt: r.bool()?,
                        hidden: r.bool()?,
                        sort: r.i32()?,
                    });
                }
                end(&r)?;
                groups.sort_by_key(|g| g.sort);
                self.groups = groups;
            }
            SYNC_CONFIG_CHANNEL => {
                if bytes.len() > 1_048_576 {
                    return Err(Error::new("Waystones config too large"));
                }
                self.config = bytes.to_vec();
            }
            UPDATE_WAYSTONE_CHANNEL => {
                let updated = Destination::read(&mut r)?;
                end(&r)?;
                if let Some(known) = self.known.get_mut(&updated.kind) {
                    if let Some(old) = known.iter_mut().find(|d| d.id == updated.id) {
                        *old = updated;
                    }
                }
            }
            WAYSTONE_REMOVED_CHANNEL => {
                let kind = r.string(32767)?;
                let id = r.uuid()?;
                r.bool()?;
                end(&r)?;
                if let Some(known) = self.known.get_mut(&kind) {
                    known.retain(|d| d.id != id);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
fn positive_short(r: &mut Reader<'_>) -> Result<usize> {
    usize::try_from(r.i16()?).map_err(|_| Error::new("negative Waystones count"))
}
fn end(r: &Reader<'_>) -> Result<()> {
    if r.remaining() != 0 {
        Err(Error::new("trailing Waystones data"))
    } else {
        Ok(())
    }
}

pub(super) struct State {
    mode: KindMode,
    source: Option<Destination>,
    target_kind: Option<String>,
    destinations: Vec<Destination>,
    offset: usize,
    search: String,
    focused: bool,
    edit_pos: Option<[i32; 3]>,
    edit_uuid: u128,
    edit_name: String,
    edit_visibility: i32,
    visibility_options: Vec<i32>,
    modifier_count: i32,
    error_msg: Option<String>,
    group_count: usize,
    globals: Globals,
    active_group: Option<String>,
    player_dimension: String,
    player_position: [f64; 3],
    pending: Vec<(&'static str, Vec<u8>)>,
    close_requested: bool,
    edit_saved: bool,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Result<Self> {
        if id == EDIT_ID {
            return Self::decode_edit(extra);
        }
        if id == MODIFIERS_ID {
            return Self::decode_modifiers(extra);
        }
        Self::decode(extra)
    }

    /// WaystoneModifierMenu extra data is PersonalizedWaystoneImpl.STREAM_CODEC.
    fn decode_modifiers(extra: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(extra);
        let waystone = Destination::read(&mut reader)?;
        if reader.remaining() != 0 {
            return Err(Error::new("trailing Waystones modifier data"));
        }
        let edit_pos = Some(waystone.position);
        let edit_uuid = waystone.id;
        let edit_name = waystone.name.clone();
        let edit_visibility = waystone.visibility;
        Ok(Self {
            mode: KindMode::Modifiers,
            source: Some(waystone),
            target_kind: None,
            destinations: Vec::new(),
            offset: 0,
            search: String::new(),
            focused: false,
            edit_pos,
            edit_uuid,
            edit_name,
            edit_visibility,
            visibility_options: Vec::new(),
            modifier_count: 0,
            error_msg: None,
            group_count: 0,
            globals: Globals::default(),
            active_group: None,
            player_dimension: String::new(),
            player_position: [0.0; 3],
            pending: Vec::new(),
            close_requested: false,
            edit_saved: false,
        })
    }

    pub(super) fn decode_edit(extra: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(extra);
        let edit_pos = Some(unpack_block_pos(reader.i64()?));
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
        // WaystoneEditScreen.init focuses the name field only when canEdit and it is empty.
        let focused = error_msg.is_none() && dest.name.is_empty();
        let edit_uuid = dest.id;
        let edit_name = dest.name.clone();
        let edit_visibility = dest.visibility;
        Ok(Self {
            mode: KindMode::Edit,
            source: Some(dest),
            target_kind: None,
            destinations: Vec::new(),
            offset: 0,
            search: String::new(),
            focused,
            edit_pos,
            edit_uuid,
            edit_name,
            edit_visibility,
            visibility_options,
            modifier_count,
            error_msg,
            group_count: 0,
            globals: Globals::default(),
            active_group: None,
            player_dimension: String::new(),
            player_position: [0.0; 3],
            pending: Vec::new(),
            close_requested: false,
            edit_saved: false,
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
            edit_pos: None,
            edit_uuid: 0,
            edit_name: String::new(),
            edit_visibility: 0,
            visibility_options: Vec::new(),
            modifier_count: 0,
            error_msg: None,
            group_count: 0,
            globals: Globals::default(),
            active_group: None,
            player_dimension: String::new(),
            player_position: [0.0; 3],
            pending: Vec::new(),
            close_requested: false,
            edit_saved: false,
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
        if self.globals.payload(channel, bytes)? {
            self.group_count = self.globals.groups.len();
            if !matches!(channel, UPDATE_WAYSTONE_CHANNEL | WAYSTONE_REMOVED_CHANNEL) {
                self.sort_destinations();
                return Ok(true);
            }
        }
        let mut r = Reader::new(bytes);
        match channel {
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
                    self.sort_destinations();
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
            _ => Ok(false),
        }
    }

    pub(super) fn set_globals(&mut self, globals: &Globals) {
        self.globals = globals.clone();
        self.group_count = globals.groups.len();
        self.sort_destinations();
    }
    pub(super) fn set_player_context(&mut self, dimension: &str, position: [f64; 3]) {
        self.player_dimension = dimension.to_owned();
        self.player_position = position;
        self.sort_destinations();
    }
    fn sort_destinations(&mut self) {
        let mode = self.globals.sort_mode;
        let sorting = &self.globals.sorting;
        let dimension = &self.player_dimension;
        let player = self.player_position;
        let manual = |id| sorting.iter().position(|v| *v == id).unwrap_or(usize::MAX);
        let distance = |d: &Destination| {
            d.position
                .iter()
                .zip(player)
                .map(|(a, b)| (*a as f64 + 0.5 - b).powi(2))
                .sum::<f64>()
        };
        self.destinations.sort_by(|a, b| {
            (!a.return_portal)
                .cmp(&!b.return_portal)
                .then_with(|| match mode {
                    1 => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    2 => (a.dimension != *dimension)
                        .cmp(&(b.dimension != *dimension))
                        .then_with(|| distance(a).total_cmp(&distance(b))),
                    _ => std::cmp::Ordering::Equal,
                })
                .then_with(|| manual(a.id).cmp(&manual(b.id)))
        });
        self.offset = self.offset.min(self.max_offset());
    }
    fn available_groups(&self) -> Vec<&Group> {
        self.globals
            .groups
            .iter()
            .filter(|g| !g.hidden && self.destinations.iter().any(|d| d.groups.contains(&g.id)))
            .collect()
    }
    fn cooldown_text(&self) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis().min(i64::MAX as u128) as i64);
        self.globals
            .cooldowns
            .iter()
            .filter(|(_, until)| **until > now)
            .map(|(key, until)| {
                format!(
                    "{} {}s",
                    key.rsplit(':').next().unwrap_or(key),
                    (until - now + 999) / 1000
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn matching(&self) -> impl Iterator<Item = &Destination> {
        let search = self.search.to_lowercase();
        self.destinations.iter().filter(move |destination| {
            !destination.hidden
                && (self
                    .active_group
                    .as_ref()
                    .is_none_or(|group| destination.groups.contains(group))
                    || destination.return_portal)
                && (search.is_empty()
                    || destination.return_portal
                    || destination.name.to_lowercase().contains(&search))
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

    /// WaystoneEditMenu.canEdit(): the server sent no error.
    fn can_edit(&self) -> bool {
        self.error_msg.is_none()
    }

    /// WaystoneEditScreen.init: visibilityButton.active = canEdit && options.size() > 1.
    fn visibility_active(&self) -> bool {
        self.can_edit() && self.visibility_options.len() > 1
    }

    pub(super) fn push_search(&mut self, text: &str) {
        if self.mode == KindMode::Edit {
            if !self.can_edit() {
                return;
            }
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
            // WaystoneEditScreen.keyPressed returns true for every key while the name field
            // is focused; Escape still closes the screen.
            match key {
                KeyCode::Backspace => {
                    self.edit_name.pop();
                }
                KeyCode::Enter => {
                    // keyPressed: Enter or Escape with the name field focused calls onClose().
                    self.focused = false;
                    self.close_requested = true;
                }
                KeyCode::Escape => {
                    self.focused = false;
                    return false;
                }
                _ => {}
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

    /// EditWaystoneMessage.encode: writeUUID, writeUtf(name), writeEnum(visibility).
    fn edit_packet(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.uuid(self.edit_uuid);
        w.string(&self.edit_name);
        w.varint(self.edit_visibility);
        w.data
    }

    /// WaystoneEditScreen.onClose: saveWaystoneSettings() runs on every close of the edit
    /// screen unless the Save button already sent it; it sends nothing when !canEdit().
    pub(super) fn close_action(&self) -> Option<Click> {
        if self.mode != KindMode::Edit || !self.can_edit() || self.edit_saved {
            return None;
        }
        Some(Click::Send(EDIT_WAYSTONE_CHANNEL, self.edit_packet()))
    }

    /// Packets that go out before the action a click or key returned.
    pub(super) fn take_pending(&mut self) -> Vec<(&'static str, Vec<u8>)> {
        std::mem::take(&mut self.pending)
    }

    /// True once when the screen asked to close itself (Save button, Enter in the name field).
    pub(super) fn take_close_request(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if self.mode == KindMode::Modifiers {
            return Click::Ignored;
        }
        if self.mode == KindMode::Edit {
            let can_edit = self.can_edit();
            // WaystoneEditScreen.mouseClicked: right-click on the name field clears it.
            if button == 1 && can_edit && contains(EDIT_NAME, point) {
                self.edit_name.clear();
                return Click::Consumed;
            }
            if button != 0 {
                return Click::Consumed;
            }
            self.focused = contains(EDIT_NAME, point) && can_edit;
            if contains(EDIT_VISIBILITY, point) && self.visibility_active() {
                let idx = self
                    .visibility_options
                    .iter()
                    .position(|&v| v == self.edit_visibility)
                    .map_or(0, |i| (i + 1) % self.visibility_options.len());
                self.edit_visibility = self.visibility_options[idx];
                return Click::Consumed;
            }
            // The Save button runs onClose(): saveWaystoneSettings(), then the screen closes
            // without a second save.
            if contains(EDIT_SAVE, point) && can_edit {
                self.close_requested = true;
                self.edit_saved = true;
                return Click::Send(EDIT_WAYSTONE_CHANNEL, self.edit_packet());
            }
            // The modifier button is active only when canEdit: saveWaystoneSettings() first,
            // then RequestManageWaystoneModifiersMessage(Waystone.getPos()).
            if contains(EDIT_MODIFIERS, point)
                && can_edit
                && let Some(waystone) = &self.source
            {
                let mut w = Writer::new();
                w.i64(pack_block_pos(waystone.position));
                let request = w.data;
                let save = self.edit_packet();
                self.pending.push((EDIT_WAYSTONE_CHANNEL, save));
                return Click::Send(MANAGE_MODIFIERS_CHANNEL, request);
            }
            return Click::Consumed;
        }
        if button == 0 && contains([8.0, 174.0, 82.0, 15.0], point) {
            let ids: Vec<_> = self
                .available_groups()
                .into_iter()
                .map(|g| g.id.clone())
                .collect();
            self.active_group = match self
                .active_group
                .as_ref()
                .and_then(|id| ids.iter().position(|v| v == id))
            {
                Some(index) => ids.get(index + 1).cloned(),
                None => ids.first().cloned(),
            };
            self.offset = 0;
            return Click::Consumed;
        }
        if button == 0 && contains([94.0, 174.0, 96.0, 15.0], point) {
            self.globals.sort_mode = (self.globals.sort_mode + 1) % 3;
            self.sort_destinations();
            let mut w = Writer::new();
            w.varint(self.globals.sort_mode);
            return Click::Send("waystones:serverbound_set_preferences", w.data);
        }
        if button == 0 {
            if let Some(destination) = self
                .visible()
                .enumerate()
                .find(|(i, _)| {
                    let [_, y, _, h] = row(*i);
                    contains([216.0, y, 18.0, h], point)
                })
                .map(|(_, d)| d.id)
            {
                let mut w = Writer::new();
                w.uuid(destination);
                w.uuid(0);
                return Click::Send("waystones:sort_waystone", w.data);
            }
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
            "sort_mode": self.globals.sort_mode,
            "sorting": self.globals.sorting.iter().map(|id|format!("{id:032x}")).collect::<Vec<_>>(),
            "cooldowns": self.globals.cooldowns,
            "config_bytes": self.globals.config.len(),
            "active_group": self.active_group,
            "group_details":self.globals.groups.iter().map(|g|json!({"id":g.id,"name":g.name,"icon":g.icon,"color":g.color,"inbuilt":g.inbuilt,"hidden":g.hidden,"sort":g.sort})).collect::<Vec<_>>(),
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
                    self.can_edit(),
                ),
                node(
                    "waystones-edit-visibility".into(),
                    Kind::Button,
                    format!("Visibility ({})", self.edit_visibility),
                    EDIT_VISIBILITY,
                    self.visibility_active(),
                ),
                node(
                    "waystones-edit-save".into(),
                    Kind::Button,
                    "Save".into(),
                    EDIT_SAVE,
                    self.can_edit(),
                ),
                node(
                    "waystones-edit-modifiers".into(),
                    Kind::Button,
                    "Modifiers".into(),
                    EDIT_MODIFIERS,
                    self.can_edit(),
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
        for (index, destination) in self.visible().enumerate() {
            let [_, y, _, h] = row(index);
            nodes.push(node(
                format!("waystones-pin-{:032x}", destination.id),
                Kind::Button,
                "Move first".into(),
                [216.0, y, 18.0, h],
                true,
            ));
        }
        nodes.push(node(
            "waystones-group".into(),
            Kind::Button,
            self.active_group
                .as_ref()
                .and_then(|id| self.globals.groups.iter().find(|g| g.id == *id))
                .map_or("All groups".into(), |g| g.name.clone()),
            [8.0, 174.0, 82.0, 15.0],
            true,
        ));
        nodes.push(node(
            "waystones-sort".into(),
            Kind::Button,
            ["Manual", "Name", "Distance"][self.globals.sort_mode as usize].into(),
            [94.0, 174.0, 96.0, 15.0],
            true,
        ));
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
                self.visibility_active(),
            );
            button(batch, EDIT_SAVE, "Save", self.can_edit());
            button(batch, EDIT_MODIFIERS, "Modifiers", self.can_edit());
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
            let [_, y, _, h] = row(index);
            button(batch, [216.0, y, 18.0, h], "^", true);
        }
        button(
            batch,
            [8.0, 174.0, 82.0, 15.0],
            self.active_group
                .as_ref()
                .and_then(|id| self.globals.groups.iter().find(|g| g.id == *id))
                .map_or("All groups", |g| g.name.as_str()),
            true,
        );
        button(
            batch,
            [94.0, 174.0, 96.0, 15.0],
            ["Manual", "Name", "Distance"][self.globals.sort_mode as usize],
            true,
        );
        text(
            batch,
            &self.cooldown_text(),
            [8.0, 165.0, 226.0, 8.0],
            0xff995500,
        );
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
        Some(tests::fixture_modifiers())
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

    fn edit_extra(name: &str, error: Option<&str>, options: &[i32]) -> Vec<u8> {
        let mut edit_extra = Writer::new();
        edit_extra.i64(pack_block_pos([12, 70, -8]));
        fixture_destination(&mut edit_extra, 0xABCD, name, None, false);
        edit_extra.i32(2);
        edit_extra.bool(error.is_some());
        if let Some(error) = error {
            edit_extra.nbt(&Tag::String(error.into()));
        }
        edit_extra.varint(options.len() as i32);
        for &option in options {
            edit_extra.varint(option);
        }
        edit_extra.data
    }

    pub(super) fn fixture_edit() -> Vec<u8> {
        edit_extra("Spawn", None, &[0, 2])
    }

    pub(super) fn fixture_modifiers() -> Vec<u8> {
        let mut extra = Writer::new();
        fixture_destination(&mut extra, 0xBEEF, "Mine", None, false);
        extra.data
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
        let mods =
            super::super::Menu::open(MODIFIERS_ID, None, &fixture_modifiers(), None).unwrap();
        assert_eq!(mods.slot_count(), MODIFIER_SLOTS);
        assert!(!mods.hides_inventory());
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 0), Some(300));
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 5), Some(9));
        assert_eq!(mods.incoming_slot(MODIFIERS_ID, 40), Some(8));
    }
    #[test]
    fn global_preferences_received_before_open_sort_rows_and_pin_exact_uuid() {
        let mut globals = Globals::default();
        let mut sorting = Writer::new();
        sorting.i16(2);
        sorting.uuid(2);
        sorting.uuid(1);
        assert!(
            globals
                .payload(SORTING_INDEX_CHANNEL, &sorting.data)
                .unwrap()
        );
        let mut extra = Writer::new();
        extra.bool(false);
        extra.varint(2);
        fixture_destination(&mut extra, 1, "Zebra", None, false);
        fixture_destination(&mut extra, 2, "Alpha", None, false);
        extra.varint(0);
        extra.bool(false);
        let mut state = State::decode(&extra.data).unwrap();
        state.set_globals(&globals);
        assert_eq!(state.visible().next().unwrap().id, 2);
        assert!(globals.payload(SET_PREFERENCES_CHANNEL, &[1]).unwrap());
        state.set_globals(&globals);
        assert_eq!(state.visible().next().unwrap().name, "Alpha");
        let Click::Send(channel, bytes) = state.click((220.0, ROW_TOP + 2.0), 0) else {
            panic!("missing pin")
        };
        assert_eq!(channel, "waystones:sort_waystone");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.uuid().unwrap(), 2);
        assert_eq!(r.uuid().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
        assert!(globals.payload(SORTING_INDEX_CHANNEL, &[0, 1]).is_err());
        assert_eq!(globals.sorting, vec![2, 1]);
        let Click::Send(channel, bytes) = state.click((96.0, 176.0), 0) else {
            panic!("missing sort preference")
        };
        assert_eq!(channel, "waystones:serverbound_set_preferences");
        assert_eq!(bytes, [2]);
    }

    #[test]
    fn distance_sort_uses_dimension_then_center_distance_and_groups_are_retained() {
        let mut extra = Writer::new();
        extra.bool(false);
        extra.varint(2);
        fixture_destination(&mut extra, 1, "Far", None, false);
        fixture_destination(&mut extra, 2, "Near", None, false);
        extra.varint(0);
        extra.bool(false);
        let mut state = State::decode(&extra.data).unwrap();
        state.destinations[0].position = [100, 0, 0];
        state.destinations[1].position = [1, 0, 0];
        let mut globals = Globals::default();
        globals.sort_mode = 2;
        state.set_globals(&globals);
        state.set_player_context("minecraft:overworld", [0.0, 0.0, 0.0]);
        assert_eq!(state.visible().next().unwrap().id, 2);
        state
            .destinations
            .iter_mut()
            .find(|d| d.id == 2)
            .unwrap()
            .dimension = "minecraft:the_nether".into();
        state.sort_destinations();
        assert_eq!(state.visible().next().unwrap().id, 1);
        let mut groups = Writer::new();
        groups.i16(1);
        groups.string("waystones:test_group");
        groups.nbt(&Tag::String("Work".into()));
        groups.string("waystones:waystone");
        groups.i32(0x123456);
        groups.bool(false);
        groups.bool(false);
        groups.i32(7);
        globals
            .payload(WAYSTONE_GROUPS_CHANNEL, &groups.data)
            .unwrap();
        state.set_globals(&globals);
        assert_eq!(state.available_groups()[0].name, "Work");
        state.click((10.0, 176.0), 0);
        assert_eq!(state.active_group.as_deref(), Some("waystones:test_group"));
        let mut cooldown = Writer::new();
        cooldown.u8(1);
        cooldown.string("waystones:custom_rule");
        cooldown.i64(i64::MAX);
        globals
            .payload(PLAYER_COOLDOWNS_CHANNEL, &cooldown.data)
            .unwrap();
        state.set_globals(&globals);
        assert!(state.cooldown_text().contains("custom_rule"));
    }

    fn at([x, y, _, _]: [f32; 4]) -> (f32, f32) {
        (x + 2.0, y + 2.0)
    }

    #[test]
    fn edit_screen_follows_java_focus_clear_visibility_and_modifier_rules() {
        // WaystoneEditScreen.init: setInitialFocus(nameField) only when canEdit and the
        // name is empty.
        let mut edit = State::open(EDIT_ID, &fixture_edit()).unwrap();
        assert!(!edit.focused);
        assert!(
            State::open(EDIT_ID, &edit_extra("", None, &[0, 2]))
                .unwrap()
                .focused
        );
        assert!(
            !State::open(EDIT_ID, &edit_extra("", Some("Not yours"), &[0, 2]))
                .unwrap()
                .focused
        );
        // mouseClicked: a right-click over the name field clears it without moving focus.
        assert!(matches!(edit.click(at(EDIT_NAME), 1), Click::Consumed));
        assert_eq!(edit.edit_name, "");
        assert!(!edit.focused);
        edit.push_search("Town");
        // WaystoneVisbilityButton.onPress: options[(indexOf(current) + 1) % size], where an
        // unknown current value (indexOf = -1) picks options[0].
        assert_eq!(edit.edit_visibility, 1);
        for expected in [0, 2, 0] {
            assert!(matches!(
                edit.click(at(EDIT_VISIBILITY), 0),
                Click::Consumed
            ));
            assert_eq!(edit.edit_visibility, expected);
        }
        // keyPressed returns true for every key while the field is focused.
        edit.click(at(EDIT_NAME), 0);
        assert!(edit.focused);
        assert!(edit.key(KeyCode::KeyE));
        assert!(!edit.key(KeyCode::Escape));
        // EditWaystoneMessage.encode: writeUUID, writeUtf(name), writeEnum(visibility).
        let Click::Send(channel, bytes) = edit.click(at(EDIT_SAVE), 0) else {
            panic!("expected edit_waystone");
        };
        assert_eq!(channel, "waystones:edit_waystone");
        let mut r = Reader::new(&bytes);
        assert_eq!(r.uuid().unwrap(), 0xABCD);
        assert_eq!(r.string(128).unwrap(), "Town");
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
        // The modifier button sends RequestManageWaystoneModifiersMessage(
        // waystone.getPos()), the waystone's own position, not the menu BlockPos.
        let Click::Send(channel, bytes) = edit.click(at(EDIT_MODIFIERS), 0) else {
            panic!("expected request_manage_waystone_modifiers");
        };
        assert_eq!(channel, "waystones:request_manage_waystone_modifiers");
        let mut r = Reader::new(&bytes);
        let requested = r.i64().unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(requested, pack_block_pos([0, 0, 0]));
        assert_ne!(requested, pack_block_pos([12, 70, -8]));
    }

    #[test]
    fn edit_screen_locks_every_control_when_the_server_sent_an_error() {
        // canEdit() is error == null: the name field is not editable and the visibility
        // and modifier buttons are inactive.
        let mut locked =
            State::open(EDIT_ID, &edit_extra("Spawn", Some("Not yours"), &[0, 2])).unwrap();
        assert!(matches!(locked.click(at(EDIT_NAME), 0), Click::Consumed));
        assert!(!locked.focused);
        locked.click(at(EDIT_NAME), 1);
        locked.push_search("X");
        assert_eq!(locked.edit_name, "Spawn");
        locked.click(at(EDIT_VISIBILITY), 0);
        assert_eq!(locked.edit_visibility, 1);
        assert!(matches!(locked.click(at(EDIT_SAVE), 0), Click::Consumed));
        assert!(matches!(
            locked.click(at(EDIT_MODIFIERS), 0),
            Click::Consumed
        ));
        let enabled: Vec<bool> = locked.nodes((0.0, 0.0)).iter().map(|n| n.enabled).collect();
        assert_eq!(enabled, [false, false, false, false]);
        // With a single visibility option the button stays inactive even when canEdit.
        let mut single = State::open(EDIT_ID, &edit_extra("Spawn", None, &[2])).unwrap();
        single.click(at(EDIT_VISIBILITY), 0);
        assert_eq!(single.edit_visibility, 1);
        let enabled: Vec<bool> = single.nodes((0.0, 0.0)).iter().map(|n| n.enabled).collect();
        assert_eq!(enabled, [true, false, true, true]);
    }

    #[test]
    fn modifier_menu_decodes_personalized_waystone_and_uses_java_slot_layout() {
        // ModMenus: the modifier menu's extra data is PersonalizedWaystoneImpl.STREAM_CODEC,
        // the same codec as the edit menu's waystone.
        let extra = fixture_modifiers();
        let mut mods = State::open(MODIFIERS_ID, &extra).unwrap();
        assert_eq!(mods.mode, KindMode::Modifiers);
        assert_eq!(mods.edit_uuid, 0xBEEF);
        assert_eq!(mods.edit_name, "Mine");
        assert_eq!(mods.edit_pos, Some([0, 0, 0]));
        assert!(State::open(MODIFIERS_ID, &[]).is_err());
        assert!(State::open(MODIFIERS_ID, &extra[..extra.len() - 1]).is_err());
        let mut trailing = extra.clone();
        trailing.push(0);
        assert!(State::open(MODIFIERS_ID, &trailing).is_err());
        // WaystoneModifierScreen: imageHeight 196.
        assert_eq!(mods.size(), (176.0, 196.0));
        // WaystoneModifierMenu: five WaystoneModifierSlots, then main rows at 104 + r * 18
        // and the hotbar at 162.
        let own: Vec<_> = (0..MODIFIER_SLOTS)
            .map(|wire| mods.slot_position(mods.incoming_slot(wire).unwrap()))
            .collect();
        assert_eq!(
            own,
            [
                Some((80.0, 45.0)),
                Some((80.0, 17.0)),
                Some((108.0, 45.0)),
                Some((80.0, 73.0)),
                Some((52.0, 45.0)),
            ]
        );
        assert_eq!(mods.incoming_slot(5), Some(9));
        assert_eq!(mods.slot_position(9), Some((8.0, 104.0)));
        assert_eq!(mods.incoming_slot(31), Some(35));
        assert_eq!(mods.slot_position(35), Some((152.0, 140.0)));
        assert_eq!(mods.incoming_slot(32), Some(0));
        assert_eq!(mods.slot_position(0), Some((8.0, 162.0)));
        assert_eq!(mods.incoming_slot(41), None);
        assert!(matches!(mods.click((81.0, 46.0), 0), Click::Ignored));
    }

    fn edit_bytes(name: &str, visibility: i32) -> Vec<u8> {
        let mut expected = Writer::new();
        expected.uuid(0xABCD);
        expected.string(name);
        expected.varint(visibility);
        expected.data
    }

    #[test]
    fn edit_screen_saves_on_close_on_enter_and_with_the_save_button_but_never_twice() {
        // WaystoneEditScreen.onClose() = saveWaystoneSettings() + super.onClose();
        // saveWaystoneSettings sends EditWaystoneMessage(uid, nameField.getValue(),
        // visibilityButton.getVisibility()) only when menu.canEdit().
        let mut edit = State::open(EDIT_ID, &fixture_edit()).unwrap();
        edit.click(at(EDIT_NAME), 1);
        edit.push_search("Town");
        let Some(Click::Send(channel, bytes)) = edit.close_action() else {
            panic!("closing the edit screen must save");
        };
        assert_eq!(channel, "waystones:edit_waystone");
        assert_eq!(bytes, edit_bytes("Town", 1));
        assert_eq!(bytes.len(), 16 + 1 + 4 + 1);
        // keyPressed: Enter with the focused name field calls onClose(); the key itself
        // sends nothing, the close path saves once.
        edit.click(at(EDIT_NAME), 0);
        assert!(edit.focused);
        assert!(!edit.take_close_request());
        assert!(edit.key(KeyCode::Enter));
        assert!(!edit.focused);
        assert!(edit.take_close_request());
        assert!(!edit.take_close_request());
        assert!(edit.take_pending().is_empty());
        assert!(matches!(edit.close_action(), Some(Click::Send(..))));
        // The Save button is onClose(): one save, then the close must not send it again.
        let Click::Send(channel, bytes) = edit.click(at(EDIT_SAVE), 0) else {
            panic!("expected edit_waystone");
        };
        assert_eq!(channel, "waystones:edit_waystone");
        assert_eq!(bytes, edit_bytes("Town", 1));
        assert!(edit.take_close_request());
        assert!(edit.close_action().is_none());
        // Without canEdit() saveWaystoneSettings() sends nothing, and only the edit screen
        // saves.
        let locked =
            State::open(EDIT_ID, &edit_extra("Spawn", Some("Not yours"), &[0, 2])).unwrap();
        assert!(locked.close_action().is_none());
        let modifiers = State::open(MODIFIERS_ID, &fixture_modifiers()).unwrap();
        assert!(modifiers.close_action().is_none());
    }

    #[test]
    fn edit_screen_modifier_button_sends_the_save_first_then_the_modifier_request() {
        // WaystoneEditScreen.lambda$init$1: saveWaystoneSettings(), then
        // RequestManageWaystoneModifiersMessage(menu.getWaystone().getPos()).
        let mut edit = State::open(EDIT_ID, &fixture_edit()).unwrap();
        edit.click(at(EDIT_VISIBILITY), 0);
        assert_eq!(edit.edit_visibility, 0);
        let Click::Send(channel, bytes) = edit.click(at(EDIT_MODIFIERS), 0) else {
            panic!("expected request_manage_waystone_modifiers");
        };
        let mut request = Writer::new();
        request.i64(pack_block_pos([0, 0, 0]));
        assert_eq!(
            (channel, bytes),
            ("waystones:request_manage_waystone_modifiers", request.data)
        );
        // Two packets in total: the pending save goes out before the returned request.
        assert_eq!(
            edit.take_pending(),
            vec![("waystones:edit_waystone", edit_bytes("Spawn", 0))]
        );
        assert!(edit.take_pending().is_empty());
        // The screen stays open: no close request and a later close still saves.
        assert!(!edit.take_close_request());
        assert!(matches!(edit.close_action(), Some(Click::Send(..))));
    }
}
