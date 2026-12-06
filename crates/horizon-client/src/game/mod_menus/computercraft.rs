//! ComputerCraft / CC:Tweaked menus (computers, pocket computers, turtle,
//! disk drive, printer, and printout).

use std::collections::HashSet;

use super::ae2_machines::{contains, recessed_panel};
use horizon_client::{
    hud::{HudAtlas, HudBatch, rgba},
    scoreboard::{comp_text, tag_to_json},
    widgets::{Kind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer, unpack_block_pos},
    item::{Stack, decode_slot_767},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use winit::keyboard::KeyCode;

pub(super) const COMPUTER_TERMINAL_CHANNEL: &str = "computercraft:computer_terminal";
pub(super) const UPLOAD_RESULT_CHANNEL: &str = "computercraft:upload_result";
const COMPUTER_ACTION_CHANNEL: &str = "computercraft:computer_action";
const KEY_EVENT_CHANNEL: &str = "computercraft:key_event";
const MOUSE_EVENT_CHANNEL: &str = "computercraft:mouse_event";
const PASTE_EVENT_CHANNEL: &str = "computercraft:paste_event";
const UPLOAD_FILE_CHANNEL: &str = "computercraft:upload_file";

pub(super) const IDS: [&str; 7] = [
    "computercraft:computer",
    "computercraft:pocket_computer_no_term",
    "computercraft:pocket_computer_lectern",
    "computercraft:turtle",
    "computercraft:disk_drive",
    "computercraft:printer",
    "computercraft:printout",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Variant {
    Computer,
    PocketNoTerm,
    PocketLectern,
    Turtle,
    DiskDrive,
    Printer,
    Printout,
}

impl Variant {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "computercraft:computer" => Self::Computer,
            "computercraft:pocket_computer_no_term" => Self::PocketNoTerm,
            "computercraft:pocket_computer_lectern" => Self::PocketLectern,
            "computercraft:turtle" => Self::Turtle,
            "computercraft:disk_drive" => Self::DiskDrive,
            "computercraft:printer" => Self::Printer,
            "computercraft:printout" => Self::Printout,
            _ => return None,
        })
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Computer => "computercraft:computer",
            Self::PocketNoTerm => "computercraft:pocket_computer_no_term",
            Self::PocketLectern => "computercraft:pocket_computer_lectern",
            Self::Turtle => "computercraft:turtle",
            Self::DiskDrive => "computercraft:disk_drive",
            Self::Printer => "computercraft:printer",
            Self::Printout => "computercraft:printout",
        }
    }

    pub(super) fn has_terminal(self) -> bool {
        matches!(
            self,
            Self::Computer | Self::PocketNoTerm | Self::PocketLectern | Self::Turtle
        )
    }

    pub(super) fn hotbar_only(self) -> bool {
        matches!(
            self,
            Self::Computer | Self::PocketNoTerm | Self::PocketLectern
        )
    }

    pub(super) fn no_terminal_screen(self) -> bool {
        matches!(self, Self::PocketNoTerm | Self::PocketLectern)
    }

    pub(super) fn hides_inventory(self) -> bool {
        self.no_terminal_screen() || self == Self::Printout
    }

    pub(super) fn own_slots(self) -> usize {
        match self {
            Self::Computer | Self::PocketNoTerm | Self::PocketLectern => 0,
            Self::Turtle => 18,
            Self::DiskDrive => 1,
            Self::Printer => 13,
            Self::Printout => 1,
        }
    }

    pub(super) fn wire_slots(self) -> usize {
        match self {
            Self::Computer | Self::PocketNoTerm | Self::PocketLectern => 9,
            Self::Turtle => 18 + 36,
            Self::DiskDrive => 1 + 36,
            Self::Printer => 13 + 36,
            Self::Printout => 1,
        }
    }

    pub(super) fn size(self) -> (f32, f32) {
        match self {
            Self::Turtle => (295.0, 217.0),
            Self::Computer | Self::PocketNoTerm | Self::PocketLectern => (260.0, 190.0),
            Self::DiskDrive | Self::Printer => (176.0, 166.0),
            Self::Printout => (210.0, 220.0),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    Ignored,
    Consumed,
    Send(&'static str, Vec<u8>),
    Button(i32),
}

#[derive(Clone, Debug)]
pub(super) struct TerminalState {
    pub(super) colour: bool,
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) cursor_x: i32,
    pub(super) cursor_y: i32,
    pub(super) cursor_blink: bool,
    pub(super) cursor_bg: u8,
    pub(super) cursor_fg: u8,
    pub(super) contents: Vec<u8>,
}

impl TerminalState {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let colour = r.bool()?;
        let width = r.varint()?;
        let height = r.varint()?;
        let cursor_x = r.varint()?;
        let cursor_y = r.varint()?;
        let cursor_blink = r.bool()?;
        let packed = r.u8()?;
        let contents = r.byte_array(131_072)?;
        let cells = usize::try_from(width).ok().and_then(|width| {
            usize::try_from(height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        });
        if width <= 0
            || height <= 0
            || cells.and_then(|cells| cells.checked_mul(2)?.checked_add(48)) != Some(contents.len())
        {
            return Err(Error::new("invalid ComputerCraft terminal dimensions"));
        }
        Ok(Self {
            colour,
            width,
            height,
            cursor_x,
            cursor_y,
            cursor_blink,
            cursor_bg: (packed >> 4) & 0x0f,
            cursor_fg: packed & 0x0f,
            contents,
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct State {
    pub(super) variant: Variant,
    pub(super) family: i32,
    pub(super) terminal: Option<TerminalState>,
    pub(super) upload_max_size: i32,
    pub(super) lectern_pos: Option<[i32; 3]>,
    display_stack: Option<Stack>,
    pub(super) is_on: bool,
    pub(super) selected_slot: i32,
    pub(super) is_printing: bool,
    pub(super) current_page: i32,
    pub(super) focused: bool,
    pub(super) last_upload_msg: Option<String>,
    upload_result: Option<i32>,
    document_title: String,
    document_lines: Vec<(String, String)>,
    document_received: bool,
    pressed_keys: HashSet<KeyCode>,
    mouse_press: Option<(u8, [i32; 2])>,
}

impl State {
    pub(super) fn open(id: &str, extra: &[u8]) -> Option<Result<Self>> {
        let variant = Variant::from_id(id)?;
        Some(Self::decode(variant, extra))
    }

    fn decode(variant: Variant, extra: &[u8]) -> Result<Self> {
        let mut r = Reader::new(extra);
        let mut family = 0;
        let mut terminal = None;
        let mut upload_max_size = 0;
        let mut lectern_pos = None;
        let mut display_stack = None;

        if variant.has_terminal() && (variant != Variant::Computer || !extra.is_empty()) {
            family = r.varint()?;
            if !(0..=2).contains(&family) {
                return Err(Error::new("invalid ComputerCraft computer family"));
            }
            terminal = Some(TerminalState::decode(&mut r)?);
            display_stack = decode_slot_767(&mut r)?;
            upload_max_size = r.varint()?;
            if variant == Variant::PocketLectern {
                lectern_pos = Some(unpack_block_pos(r.i64()?));
            }
            if r.remaining() != 0 {
                return Err(Error::new("trailing ComputerCraft menu extra data"));
            }
        } else if !variant.has_terminal() && !extra.is_empty() {
            return Err(Error::new(
                "unexpected extra bytes on ComputerCraft container",
            ));
        }

        Ok(Self {
            variant,
            family,
            terminal,
            upload_max_size,
            lectern_pos,
            display_stack,
            is_on: false,
            selected_slot: 0,
            is_printing: false,
            current_page: 0,
            focused: variant == Variant::Turtle || variant.no_terminal_screen(),
            last_upload_msg: None,
            upload_result: None,
            document_title: String::new(),
            document_lines: Vec::new(),
            document_received: false,
            pressed_keys: HashSet::new(),
            mouse_press: None,
        })
    }

    pub(super) fn sync_printout<'a>(
        &mut self,
        title: &str,
        lines: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) {
        if self.variant != Variant::Printout {
            return;
        }
        let lines: Vec<_> = lines
            .into_iter()
            .take(337)
            .map(|(text, colors)| (text.to_owned(), colors.to_owned()))
            .collect();
        self.document_received = true;
        self.document_title = title.to_owned();
        self.document_lines = if lines.len() <= 336
            && lines.len() % 21 == 0
            && lines.iter().all(|(text, colors)| {
                text.encode_utf16().count() == 25 && colors.encode_utf16().count() == 25
            }) {
            lines
        } else {
            Vec::new()
        };
        self.current_page = self
            .current_page
            .min(self.page_count().saturating_sub(1) as i32);
    }
    fn page_count(&self) -> usize {
        self.document_lines.len().div_ceil(21).max(1)
    }

    pub(super) fn slot_count(&self) -> usize {
        self.variant.own_slots()
    }

    pub(super) fn wire_slot_count(&self) -> usize {
        self.variant.wire_slots()
    }

    pub(super) fn hides_inventory(&self) -> bool {
        self.variant.hides_inventory()
    }

    pub(super) fn filter_slots(&self, slots: &mut Vec<usize>) {
        if self.variant.no_terminal_screen() {
            slots.clear();
        } else if self.variant.hotbar_only() {
            slots.retain(|&s| s < 9);
        } else if self.variant == Variant::Printout {
            slots.retain(|&s| s >= 300);
        }
    }

    pub(super) fn incoming_slot(&self, wire: usize) -> Option<usize> {
        match self.variant {
            Variant::Computer | Variant::PocketNoTerm | Variant::PocketLectern => {
                (wire < 9).then_some(wire)
            }
            Variant::Turtle => {
                if wire < 16 {
                    Some(300 + wire)
                } else if wire < 52 {
                    let p = wire - 16;
                    match p {
                        0..27 => Some(9 + p),
                        27..36 => Some(p - 27),
                        _ => None,
                    }
                } else if wire < 54 {
                    Some(300 + 16 + (wire - 52))
                } else {
                    None
                }
            }
            Variant::DiskDrive | Variant::Printer => {
                let own = self.variant.own_slots();
                if wire < own {
                    Some(300 + wire)
                } else {
                    let p = wire - own;
                    match p {
                        0..27 => Some(9 + p),
                        27..36 => Some(p - 27),
                        _ => None,
                    }
                }
            }
            Variant::Printout => (wire == 0).then_some(300),
        }
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        match (self.variant, index) {
            (Variant::Computer | Variant::PocketNoTerm | Variant::PocketLectern, 0) => {
                self.is_on = value != 0;
            }
            (Variant::Turtle, 0) => self.is_on = value != 0,
            (Variant::Turtle, 1) => self.selected_slot = value,
            (Variant::Printer, 0) => self.is_printing = value != 0,
            (Variant::Printout, 0) => self.current_page = value.clamp(0, i32::MAX - 101),
            _ => {}
        }
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if self.variant.hotbar_only() {
            return (slot < 9).then_some((-10000.0, -10000.0));
        }
        if (0..36).contains(&slot) {
            if self.variant == Variant::Printout {
                return None;
            }
            let (px, my, hy) = match self.variant {
                Variant::Turtle => (25.0, 135.0, 193.0),
                Variant::DiskDrive | Variant::Printer => (8.0, 84.0, 142.0),
                _ => return None,
            };
            return match slot {
                0..=8 => Some((px + slot as f32 * 18.0, hy)),
                9..=35 => {
                    let idx = slot - 9;
                    Some((px + (idx % 9) as f32 * 18.0, my + (idx / 9) as f32 * 18.0))
                }
                _ => None,
            };
        }
        let own = slot.checked_sub(300)?;
        match self.variant {
            Variant::Turtle => match own {
                0..=15 => Some((
                    193.0 + (own % 4) as f32 * 18.0,
                    135.0 + (own / 4) as f32 * 18.0,
                )),
                16 => Some((271.0, 135.0)),
                17 => Some((271.0, 153.0)),
                _ => None,
            },
            Variant::DiskDrive => (own == 0).then_some((80.0, 35.0)),
            Variant::Printer => match own {
                0 => Some((13.0, 35.0)),
                1..=6 => Some((61.0 + (own - 1) as f32 * 18.0, 22.0)),
                7..=12 => Some((61.0 + (own - 7) as f32 * 18.0, 49.0)),
                _ => None,
            },
            Variant::Printout => (own == 0).then_some((-10000.0, -10000.0)),
            _ => None,
        }
    }

    fn printing_overlay(&self) -> Option<[f32; 4]> {
        (self.variant == Variant::Printer && self.is_printing)
            .then_some([34.0, 21.0, 25.0, 45.0])
    }

    fn turtle_selection(&self) -> Option<[f32; 4]> {
        if self.variant != Variant::Turtle || !(0..16).contains(&self.selected_slot) {
            return None;
        }
        Some([
            190.0 + (self.selected_slot % 4) as f32 * 18.0,
            132.0 + (self.selected_slot / 4) as f32 * 18.0,
            22.0,
            22.0,
        ])
    }

    pub(super) fn payload(&mut self, window: i32, channel: &str, bytes: &[u8]) -> Result<bool> {
        if !self.variant.has_terminal()
            || !matches!(channel, COMPUTER_TERMINAL_CHANNEL | UPLOAD_RESULT_CHANNEL)
        {
            return Ok(false);
        }
        let mut r = Reader::new(bytes);
        if r.varint()? != window {
            return Ok(false);
        }
        match channel {
            COMPUTER_TERMINAL_CHANNEL => {
                let terminal = TerminalState::decode(&mut r)?;
                if r.remaining() != 0 {
                    return Err(Error::new("trailing computer_terminal bytes"));
                }
                self.terminal = Some(terminal);
                Ok(true)
            }
            UPLOAD_RESULT_CHANNEL => {
                let result = r.varint()?;
                if !(0..=2).contains(&result) {
                    return Err(Error::new("invalid ComputerCraft upload result"));
                }
                let msg = if r.bool()? {
                    Some(comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain())
                } else {
                    None
                };
                if r.remaining() != 0 {
                    return Err(Error::new("trailing upload_result bytes"));
                }
                self.last_upload_msg = msg;
                self.upload_result = Some(result);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    pub(super) fn upload_files(
        &mut self,
        container_id: i32,
        upload_id: u128,
        files: &[(String, Vec<u8>)],
    ) -> Result<Vec<Action>> {
        if !self.variant.has_terminal()
            || self.variant.no_terminal_screen()
            || self.upload_max_size <= 0
        {
            return Err(Error::new("this computer does not accept file uploads"));
        }
        if files.is_empty() || files.len() > 32 {
            return Err(Error::new("ComputerCraft accepts between 1 and 32 files"));
        }
        let total = files.iter().try_fold(0usize, |total, (name, bytes)| {
            if name.is_empty() || name.encode_utf16().count() > 128 {
                return Err(Error::new("invalid ComputerCraft upload filename"));
            }
            total
                .checked_add(bytes.len())
                .ok_or_else(|| Error::new("upload size overflow"))
        })?;
        if total > self.upload_max_size as usize {
            return Err(Error::new("ComputerCraft upload exceeds server size limit"));
        }
        // Metadata and slices use the exact UploadFileMessage codec. Keeping the
        // metadata in its own packet leaves a fixed bound for all data packets.
        let mut first = Writer::new();
        first.varint(container_id);
        first.uuid(upload_id);
        first.u8(if total == 0 { 3 } else { 1 });
        first.varint(files.len() as i32);
        for (name, bytes) in files {
            first.string(name);
            first.varint(bytes.len() as i32);
            first.bytes(&Sha256::digest(bytes));
        }
        first.varint(0);
        let mut packets = vec![Action::Send(UPLOAD_FILE_CHANNEL, first.data)];
        let mut remaining = total;
        for (file_id, (_, bytes)) in files.iter().enumerate() {
            for (part, slice) in bytes.chunks(30 * 1024 - 64).enumerate() {
                remaining -= slice.len();
                let mut w = Writer::new();
                w.varint(container_id);
                w.uuid(upload_id);
                w.u8(if remaining == 0 { 2 } else { 0 });
                w.varint(1);
                w.u8(file_id as u8);
                w.varint((part * (30 * 1024 - 64)) as i32);
                w.bytes(&(slice.len() as u16).to_be_bytes());
                w.bytes(slice);
                packets.push(Action::Send(UPLOAD_FILE_CHANNEL, w.data));
            }
        }
        self.upload_result = None;
        self.last_upload_msg = Some("Uploading files".into());
        Ok(packets)
    }

    fn terminal_rect(&self) -> [f32; 4] {
        if self.variant == Variant::Turtle
            && let Some(terminal) = &self.terminal
        {
            return [
                27.0,
                10.0,
                terminal.width as f32 * 6.0,
                terminal.height as f32 * 9.0,
            ];
        }
        [14.0, 18.0, self.variant.size().0 - 84.0, 110.0]
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::Computer => &[("on", "Power"), ("reboot", "Reboot"), ("terminate", "Term")],
            Variant::Turtle => &[("on", "Power"), ("terminate", "Term")],
            Variant::Printout => &[("prev", "Prev"), ("next", "Next")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        if self.variant == Variant::Printout {
            [8.0 + idx as f32 * (w - 72.0), 198.0, 56.0, 15.0]
        } else if self.variant == Variant::Turtle {
            [4.0, 13.0 + idx as f32 * 16.0, 12.0, 12.0]
        } else {
            [w - 64.0, 18.0 + idx as f32 * 18.0, 56.0, 15.0]
        }
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8, container_id: i32) -> Action {
        if self.variant == Variant::Printout {
            if button != 0 {
                return Action::Ignored;
            }
            if contains(self.button_rect(0), point) {
                let target = (self.current_page - 1).max(0);
                return Action::Button(100 + target);
            }
            if contains(self.button_rect(1), point) {
                if self.document_received && self.current_page as usize + 1 >= self.page_count() {
                    return Action::Consumed;
                }
                return Action::Button(100 + self.current_page + 1);
            }
            return Action::Ignored;
        }
        if self.variant.no_terminal_screen() {
            return Action::Consumed;
        }
        if !self.variant.has_terminal() {
            return Action::Ignored;
        }
        for (idx, &(act, _)) in self.buttons().iter().enumerate() {
            if button == 0 && contains(self.button_rect(idx), point) {
                let ord = match act {
                    "terminate" => 0,
                    "on" => {
                        if self.is_on {
                            2
                        } else {
                            1
                        }
                    }
                    "reboot" => 3,
                    _ => 0,
                };
                let mut w = Writer::new();
                w.varint(container_id);
                w.varint(ord);
                return Action::Send(COMPUTER_ACTION_CHANNEL, w.data);
            }
        }
        let rect = self.terminal_rect();
        if contains(rect, point) {
            self.focused = true;
            if self.mouse_press.is_some() {
                return Action::Consumed;
            }
            let Some(cell) = self.terminal_cell(point) else {
                return Action::Consumed;
            };
            self.mouse_press = Some((button, cell));
            return Self::mouse_event(container_id, 0, i32::from(button) + 1, cell);
        }
        if self.variant != Variant::Turtle {
            self.focused = false;
        }
        Action::Ignored
    }

    fn terminal_cell(&self, point: (f32, f32)) -> Option<[i32; 2]> {
        if self.variant.no_terminal_screen() {
            return None;
        }
        let terminal = self.terminal.as_ref()?;
        let rect @ [x, y, w, h] = self.terminal_rect();
        if !contains(rect, point) {
            return None;
        }
        let column = ((point.0 - x) / (w / terminal.width as f32)) as i32 + 1;
        let row = ((point.1 - y) / (h / terminal.height as f32)) as i32 + 1;
        Some([column.min(terminal.width), row.min(terminal.height)])
    }

    fn mouse_event(window: i32, action: i32, argument: i32, [x, y]: [i32; 2]) -> Action {
        let mut w = Writer::new();
        w.varint(window);
        w.varint(action);
        w.varint(argument);
        w.varint(x);
        w.varint(y);
        Action::Send(MOUSE_EVENT_CHANNEL, w.data)
    }

    pub(super) fn mouse_drag(&mut self, point: (f32, f32), window: i32) -> Action {
        let (Some((button, previous)), Some(cell)) = (self.mouse_press, self.terminal_cell(point))
        else {
            return Action::Ignored;
        };
        if cell == previous {
            return Action::Consumed;
        }
        self.mouse_press = Some((button, cell));
        Self::mouse_event(window, 1, i32::from(button) + 1, cell)
    }

    pub(super) fn mouse_release(&mut self, point: (f32, f32), button: u8, window: i32) -> Action {
        let Some((pressed, previous)) = self.mouse_press else {
            return Action::Ignored;
        };
        if button != pressed {
            return Action::Ignored;
        }
        self.mouse_press = None;
        let cell = self.terminal_cell(point).unwrap_or(previous);
        Self::mouse_event(window, 2, i32::from(button) + 1, cell)
    }

    pub(super) fn wheel(&self, point: (f32, f32), delta: f32, window: i32) -> Action {
        let Some(cell) = self.terminal_cell(point).filter(|_| delta != 0.0) else {
            return Action::Ignored;
        };
        Self::mouse_event(window, 3, if delta < 0.0 { 1 } else { -1 }, cell)
    }

    pub(super) fn push_text(&mut self, text: &str, container_id: i32) -> Action {
        if !self.focused || !self.variant.has_terminal() || text.is_empty() {
            return Action::Ignored;
        }
        let typed = clipboard_bytes(text);
        if typed.is_empty() {
            return Action::Consumed;
        }
        let mut w = Writer::new();
        w.varint(container_id);
        if let [byte] = typed.as_slice() {
            w.varint(3); // CHAR
            w.i32(i32::from(*byte));
            return Action::Send(KEY_EVENT_CHANNEL, w.data);
        }
        w.byte_array(&typed);
        Action::Send(PASTE_EVENT_CHANNEL, w.data)
    }

    pub(super) fn paste(&self, text: &str, container_id: i32) -> Action {
        if !self.focused || !self.variant.has_terminal() {
            return Action::Ignored;
        }
        let typed = clipboard_bytes(text);
        if typed.is_empty() {
            return Action::Consumed;
        }
        let mut w = Writer::new();
        w.varint(container_id);
        w.byte_array(&typed);
        Action::Send(PASTE_EVENT_CHANNEL, w.data)
    }
    fn glfw_key(key: KeyCode) -> Option<i32> {
        use KeyCode::*;

        Some(match key {
            Space => 32,
            Quote => 39,
            Comma => 44,
            Minus => 45,
            Period => 46,
            Slash => 47,
            Digit0 => 48,
            Digit1 => 49,
            Digit2 => 50,
            Digit3 => 51,
            Digit4 => 52,
            Digit5 => 53,
            Digit6 => 54,
            Digit7 => 55,
            Digit8 => 56,
            Digit9 => 57,
            Semicolon => 59,
            Equal => 61,
            KeyA => 65,
            KeyB => 66,
            KeyC => 67,
            KeyD => 68,
            KeyE => 69,
            KeyF => 70,
            KeyG => 71,
            KeyH => 72,
            KeyI => 73,
            KeyJ => 74,
            KeyK => 75,
            KeyL => 76,
            KeyM => 77,
            KeyN => 78,
            KeyO => 79,
            KeyP => 80,
            KeyQ => 81,
            KeyR => 82,
            KeyS => 83,
            KeyT => 84,
            KeyU => 85,
            KeyV => 86,
            KeyW => 87,
            KeyX => 88,
            KeyY => 89,
            KeyZ => 90,
            BracketLeft => 91,
            Backslash => 92,
            BracketRight => 93,
            Backquote => 96,
            Enter => 257,
            Tab => 258,
            Backspace => 259,
            Insert => 260,
            Delete => 261,
            ArrowRight => 262,
            ArrowLeft => 263,
            ArrowDown => 264,
            ArrowUp => 265,
            PageUp => 266,
            PageDown => 267,
            Home => 268,
            End => 269,
            CapsLock => 280,
            ScrollLock => 281,
            NumLock => 282,
            PrintScreen => 283,
            Pause => 284,
            F1 => 290,
            F2 => 291,
            F3 => 292,
            F4 => 293,
            F5 => 294,
            F6 => 295,
            F7 => 296,
            F8 => 297,
            F9 => 298,
            F10 => 299,
            F11 => 300,
            F12 => 301,
            Numpad0 => 320,
            Numpad1 => 321,
            Numpad2 => 322,
            Numpad3 => 323,
            Numpad4 => 324,
            Numpad5 => 325,
            Numpad6 => 326,
            Numpad7 => 327,
            Numpad8 => 328,
            Numpad9 => 329,
            NumpadDecimal => 330,
            NumpadDivide => 331,
            NumpadMultiply => 332,
            NumpadSubtract => 333,
            NumpadAdd => 334,
            NumpadEnter => 335,
            NumpadEqual => 336,
            ShiftLeft => 340,
            ControlLeft => 341,
            AltLeft => 342,
            SuperLeft => 343,
            ShiftRight => 344,
            ControlRight => 345,
            AltRight => 346,
            SuperRight => 347,
            ContextMenu => 348,
            _ => return None,
        })
    }

    fn key_event(container_id: i32, action: i32, glfw: i32) -> Action {
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(action);
        w.i32(glfw);
        Action::Send(KEY_EVENT_CHANNEL, w.data)
    }

    pub(super) fn key(&mut self, key: KeyCode, container_id: i32) -> Action {
        if !self.focused || !self.variant.has_terminal() {
            return Action::Ignored;
        }
        if key == KeyCode::Escape {
            self.focused = false;
            return Action::Ignored;
        }
        let Some(glfw) = Self::glfw_key(key) else {
            return Action::Consumed;
        };
        let action = if self.pressed_keys.insert(key) { 0 } else { 1 };
        Self::key_event(container_id, action, glfw)
    }

    pub(super) fn key_release(&mut self, key: KeyCode, container_id: i32) -> Action {
        if !self.pressed_keys.remove(&key) {
            return Action::Ignored;
        }
        Self::glfw_key(key).map_or(Action::Ignored, |glfw| {
            Self::key_event(container_id, 2, glfw)
        })
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "id": self.variant.id(),
            "family": self.family,
            "is_on": self.is_on,
            "selected_slot": self.selected_slot,
            "is_printing": self.is_printing,
            "current_page": self.current_page,
            "upload_max_size": self.upload_max_size,
            "upload_result": self.upload_result,
            "upload_message": self.last_upload_msg,
            "document_title": self.document_title,
            "document_pages": self.page_count(),
            "document_lines": self.document_lines.len(),
            "lectern": self.lectern_pos,
            "display_stack": self.display_stack.as_ref().map(|stack| json!({
                "item": stack.item,
                "count": stack.count,
            })),
            "terminal": self.terminal.as_ref().map(|t| json!({
                "width": t.width,
                "height": t.height,
                "colour": t.colour,
                "bytes": t.contents.len(),
            })),
        })
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32)) -> Vec<Node> {
        let mut out: Vec<Node> = self
            .buttons()
            .iter()
            .enumerate()
            .map(|(idx, (id, label))| {
                let [x, y, w, h] = self.button_rect(idx);
                Node {
                    id: format!("{}-{id}", self.variant.id()),
                    kind: Kind::Button,
                    label: Some((*label).to_owned()),
                    rect: [ox + x, oy + y, w, h],
                    enabled: if self.variant == Variant::Printout {
                        if idx == 0 {
                            self.current_page > 0
                        } else {
                            !self.document_received
                                || (self.current_page as usize + 1 < self.page_count())
                        }
                    } else {
                        true
                    },
                }
            })
            .collect();
        if self.variant.has_terminal() && !self.variant.no_terminal_screen() {
            let [x, y, w, h] = self.terminal_rect();
            out.push(Node {
                id: format!("{}-terminal", self.variant.id()),
                kind: Kind::Field,
                label: Some("Terminal".into()),
                rect: [ox + x, oy + y, w, h],
                enabled: true,
            });
        }
        out
    }

    fn draw_terminal(
        terminal: &TerminalState,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        [x, y, width, height]: [f32; 4],
    ) {
        let columns = terminal.width as usize;
        let rows = terminal.height as usize;
        let cell_width = width / columns as f32;
        let cell_height = height / rows as f32;
        let (screen, palette) = terminal.contents.split_at(columns * rows * 2);
        let color = |index: u8| {
            let i = (15 - usize::from(index)) * 3;
            let (r, g, b) = (palette[i], palette[i + 1], palette[i + 2]);
            if terminal.colour {
                rgba(r, g, b, 255)
            } else {
                let gray = ((u16::from(r) + u16::from(g) + u16::from(b)) / 3) as u8;
                rgba(gray, gray, gray, 255)
            }
        };
        for (row, line) in screen.chunks_exact(columns * 2).enumerate() {
            let (chars, colors) = line.split_at(columns);
            let gy = y + row as f32 * cell_height;
            for (column, (&ch, &packed)) in chars.iter().zip(colors).enumerate() {
                let gx = x + column as f32 * cell_width;
                batch.fill(atlas, gx, gy, cell_width, cell_height, color(packed >> 4));
                if ch.is_ascii_graphic() || ch >= 160 {
                    let mut glyph = [0; 4];
                    let glyph = char::from(ch).encode_utf8(&mut glyph);
                    let start = batch.vertices.len();
                    batch.text(atlas, glyph, gx, gy, color(packed & 15), false);
                    batch.scale_since(start, gx, gy, cell_width / 6.0, cell_height / 9.0);
                }
            }
        }
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        cursor: (f32, f32),
        background_drawn: bool,
    ) {
        if self.variant.no_terminal_screen() {
            let message = "Pocket computer open. Press ESC to close.";
            let (x, _) = batch.centered_origin(HudBatch::text_width(atlas, message), 0.0);
            batch.text(atlas, message, x, 10.0, u32::MAX, true);
            return;
        }
        if !background_drawn {
            let (w, h) = self.variant.size();
            recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        }
        if let Some([x, y, w, h]) = self.printing_overlay()
            && let Some(mut rect) = atlas.sprites.get("computercraft:gui/printer").copied()
        {
            let du = (rect.u1 - rect.u0) / 256.0;
            let dv = (rect.v1 - rect.v0) / 256.0;
            rect.u0 += 176.0 * du;
            rect.u1 = rect.u0 + w * du;
            rect.v1 = rect.v0 + h * dv;
            batch.rect_uv(ox + x, oy + y, w, h, rect, u32::MAX);
        }
        if let Some([x, y, w, h]) = self.turtle_selection() {
            let color = if self.family == 1 { 0xffffd847 } else { 0xffeeeeee };
            batch.fill(atlas, ox + x, oy + y, w, 2.0, color);
            batch.fill(atlas, ox + x, oy + y + h - 2.0, w, 2.0, color);
            batch.fill(atlas, ox + x, oy + y + 2.0, 2.0, h - 4.0, color);
            batch.fill(atlas, ox + x + w - 2.0, oy + y + 2.0, 2.0, h - 4.0, color);
        }
        let heading = if self.variant == Variant::Printout && !self.document_title.is_empty() {
            &self.document_title
        } else if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        if self.variant != Variant::Turtle {
            batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        }
        if self.variant.has_terminal() {
            let [tx, ty, tw, th] = self.terminal_rect();
            recessed_panel(batch, atlas, [ox + tx, oy + ty, tw, th], 0xff111111);
            if self.is_on || self.variant == Variant::Turtle {
                if let Some(terminal) = &self.terminal {
                    Self::draw_terminal(terminal, batch, atlas, [ox + tx, oy + ty, tw, th]);
                }
            } else {
                batch.text(
                    atlas,
                    "Off",
                    ox + tx + 4.0,
                    oy + ty + 4.0,
                    0xffeeeeee,
                    false,
                );
            }
        } else if self.variant == Variant::Printout {
            recessed_panel(
                batch,
                atlas,
                [ox + 24.0, oy + 22.0, 158.0, 174.0],
                0xfffff7dc,
            );
            for (row, (text, colors)) in self
                .document_lines
                .iter()
                .skip(self.current_page as usize * 21)
                .take(21)
                .enumerate()
            {
                for (column, (ch, color)) in text.chars().zip(colors.chars()).enumerate() {
                    let index = color.to_digit(16).unwrap_or(15) as usize;
                    let palette = [
                        0xfff0f0f0, 0xfff2b233, 0xffe57fd8, 0xff99b2f2, 0xffdede6c, 0xff7fcc19,
                        0xfff2b2cc, 0xff4c4c4c, 0xff999999, 0xff4c99b2, 0xffb266e5, 0xff3366cc,
                        0xff7f664c, 0xff57a64e, 0xffcc4c4c, 0xff111111,
                    ];
                    let mut glyph = [0; 4];
                    batch.text(
                        atlas,
                        ch.encode_utf8(&mut glyph),
                        ox + 28.0 + column as f32 * 6.0,
                        oy + 25.0 + row as f32 * 8.0,
                        palette[index],
                        false,
                    );
                }
            }
            let line = format!("{}/{}", self.current_page + 1, self.page_count());
            batch.text(atlas, &line, ox + 86.0, oy + 202.0, 0xff202020, false);
        }
        let point = (cursor.0 - ox, cursor.1 - oy);
        for (idx, (_, label)) in self.buttons().iter().enumerate() {
            let rect @ [x, y, bw, bh] = self.button_rect(idx);
            let fill = if contains(rect, point) {
                0xffeeeeee
            } else {
                0xffaaaaaa
            };
            recessed_panel(batch, atlas, [ox + x, oy + y, bw, bh], fill);
            let label = if self.variant == Variant::Turtle {
                if idx == 0 { "P" } else { "T" }
            } else {
                label
            };
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
    }
}

fn clipboard_bytes(text: &str) -> Vec<u8> {
    text.chars()
        .filter_map(terminal_char)
        .take_while(|c| !matches!(*c, 0 | 10 | 13))
        .take(512)
        .collect()
}
fn terminal_char(ch: char) -> Option<u8> {
    let n = ch as u32;
    if matches!(n,0|9|10|13|32..=126|160..=255) {
        return Some(n as u8);
    }
    if (0x1fb00..=0x1fb13).contains(&n) {
        return Some((n + 129 - 0x1fb00) as u8);
    }
    if (0x1fb14..=0x1fb1d).contains(&n) {
        return Some((n + 150 - 0x1fb14) as u8);
    }
    Some(match n {
        0x263a => 1,
        0x263b => 2,
        0x2665 => 3,
        0x2666 => 4,
        0x2663 => 5,
        0x2660 => 6,
        0x2022 => 7,
        0x25d8 => 8,
        0x2642 => 11,
        0x2640 => 12,
        0x266a => 14,
        0x266b => 15,
        0x25ba => 16,
        0x25c4 => 17,
        0x2195 => 18,
        0x203c => 19,
        0x25ac => 22,
        0x21a8 => 23,
        0x2191 => 24,
        0x2193 => 25,
        0x2192 => 26,
        0x2190 => 27,
        0x221f => 28,
        0x2194 => 29,
        0x25b2 => 30,
        0x25bc => 31,
        0x1fb99 => 127,
        0x258c => 149,
        _ => return None,
    })
}

#[cfg(test)]
pub(super) fn fixture_extra(id: &str) -> Option<Vec<u8>> {
    let variant = Variant::from_id(id)?;
    Some(match variant {
        // TurtleBlockEntity creates a 39 by 13 terminal.
        Variant::Turtle => tests::terminal_extra_with_size(false, 39, 13),
        _ if variant.has_terminal() => tests::terminal_extra(variant == Variant::PocketLectern),
        _ => Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;
    use horizon_world::nbt::Tag;

    #[test]
    fn uploads_use_sha256_metadata_and_bounded_ordered_slices() {
        let mut state = State::open("computercraft:computer", &terminal_extra(false))
            .unwrap()
            .unwrap();
        state.upload_max_size = 100_000;
        let bytes: Vec<_> = (0..70_000).map(|i| i as u8).collect();
        let packets = state
            .upload_files(8, 37, &[("program.lua".into(), bytes.clone())])
            .unwrap();
        let Action::Send(channel, metadata) = &packets[0] else {
            panic!("missing metadata")
        };
        assert_eq!(*channel, UPLOAD_FILE_CHANNEL);
        let mut r = Reader::new(metadata);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.uuid().unwrap(), 37);
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.string(128).unwrap(), "program.lua");
        assert_eq!(r.varint().unwrap(), 70_000);
        assert_eq!(r.bytes(32).unwrap(), Sha256::digest(&bytes).as_slice());
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.remaining(), 0);
        let mut rebuilt = Vec::new();
        for (index, packet) in packets.iter().enumerate().skip(1) {
            let Action::Send(_, data) = packet else {
                panic!("missing slice")
            };
            assert!(data.len() <= 30 * 1024);
            let mut r = Reader::new(data);
            assert_eq!(r.varint().unwrap(), 8);
            assert_eq!(r.uuid().unwrap(), 37);
            assert_eq!(
                r.u8().unwrap(),
                if index + 1 == packets.len() { 2 } else { 0 }
            );
            assert_eq!(r.varint().unwrap(), 1);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.varint().unwrap() as usize, rebuilt.len());
            let size = r.u16().unwrap() as usize;
            rebuilt.extend_from_slice(r.bytes(size).unwrap());
            assert_eq!(r.remaining(), 0);
        }
        assert_eq!(rebuilt, bytes);
        assert!(
            state
                .upload_files(8, 38, &[("x".repeat(129), vec![])])
                .is_err()
        );
        state.upload_max_size = 1;
        assert!(
            state
                .upload_files(8, 38, &[("x".into(), vec![0; 2])])
                .is_err()
        );
    }

    pub(super) fn terminal_extra(lectern: bool) -> Vec<u8> {
        terminal_extra_with_size(lectern, 51, 19)
    }

    pub(super) fn terminal_extra_with_size(lectern: bool, width: i32, height: i32) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(0); // family
        // TerminalState
        w.bool(true); // Colour.
        w.varint(width);
        w.varint(height);
        w.varint(0);
        w.varint(0);
        w.bool(true);
        w.u8(0);
        w.byte_array(&vec![0; (width * height * 2 + 48) as usize]);
        w.varint(0); // empty display_stack
        w.varint(1024); // upload_max_size
        if lectern {
            w.i64(pack_block_pos([5, 70, 5]));
        }
        w.data
    }

    #[test]
    fn opens_all_seven_cc_menus_and_handles_terminal_io() {
        assert_eq!(IDS.len(), 7);
        for &id in &IDS {
            let v = Variant::from_id(id).unwrap();
            let extra = match v {
                Variant::PocketLectern => terminal_extra(true),
                _ if v.has_terminal() => terminal_extra(false),
                _ => Vec::new(),
            };
            let st = State::open(id, &extra).unwrap().unwrap();
            if v.has_terminal() {
                let terminal = st.terminal.as_ref().unwrap();
                assert!(terminal.colour);
                assert_eq!((terminal.width, terminal.height), (51, 19));
            }
            for wire in 0..st.wire_slot_count() {
                if let Some(internal) = st.incoming_slot(wire) {
                    assert!(st.slot_position(internal).is_some());
                }
            }
            let _ = st.nodes((0.0, 0.0));
            let _ = st.status();
        }

        // Hotbar-only computer filter
        let mut comp = State::open("computercraft:computer", &terminal_extra(false))
            .unwrap()
            .unwrap();
        let mut slots = (0..36).collect();
        comp.filter_slots(&mut slots);
        assert_eq!(slots, (0..9).collect::<Vec<_>>());

        // Focus terminal, type text, press Enter, receive upload_result
        let term_rect = comp.terminal_rect();
        let Action::Send(ch, _) = comp.click((term_rect[0] + 5.0, term_rect[1] + 5.0), 0, 10)
        else {
            panic!("expected mouse_event");
        };
        assert_eq!(ch, MOUSE_EVENT_CHANNEL);
        assert!(comp.focused());
        let Action::Send(ch_paste, _) = comp.push_text("ls", 10) else {
            panic!("expected paste");
        };
        assert_eq!(ch_paste, PASTE_EVENT_CHANNEL);
        let Action::Send(ch_key, _) = comp.key(KeyCode::Enter, 10) else {
            panic!("expected key_event");
        };
        assert_eq!(ch_key, KEY_EVENT_CHANNEL);
        assert!(matches!(
            comp.key(KeyCode::Enter, 10),
            Action::Send(KEY_EVENT_CHANNEL, data) if data == [10, 1, 0, 0, 1, 1]
        ));
        assert!(matches!(
            comp.key_release(KeyCode::Enter, 10),
            Action::Send(KEY_EVENT_CHANNEL, data) if data == [10, 2, 0, 0, 1, 1]
        ));
        assert!(matches!(
            comp.key_release(KeyCode::Enter, 10),
            Action::Ignored
        ));
        let drag = (term_rect[0] + 12.0, term_rect[1] + 5.0);
        assert!(matches!(comp.click(drag, 1, 10), Action::Consumed));
        assert!(matches!(comp.mouse_release(drag, 1, 10), Action::Ignored));
        assert!(matches!(
            comp.mouse_drag(drag, 10),
            Action::Send(MOUSE_EVENT_CHANNEL, data) if data[..3] == [10, 1, 1]
        ));
        assert!(matches!(
            comp.mouse_release(drag, 0, 10),
            Action::Send(MOUSE_EVENT_CHANNEL, data) if data[..3] == [10, 2, 1]
        ));
        assert!(matches!(
            comp.wheel(drag, 1.0, 10),
            Action::Send(MOUSE_EVENT_CHANNEL, data) if data[..2] == [10, 3]
        ));

        let mut up = Writer::new();
        up.varint(10);
        up.varint(0);
        up.bool(true);
        up.nbt(&Tag::String("Uploaded".into()));
        assert!(!comp.payload(11, UPLOAD_RESULT_CHANNEL, &up.data).unwrap());
        assert!(comp.last_upload_msg.is_none());
        assert!(comp.payload(10, UPLOAD_RESULT_CHANNEL, &up.data).unwrap());
        assert_eq!(comp.last_upload_msg.as_deref(), Some("Uploaded"));

        // Printout page buttons
        let mut po = State::open("computercraft:printout", &[]).unwrap().unwrap();
        assert_eq!(po.slot_count(), 1);
        assert!(po.hides_inventory());
        let next = po.button_rect(1);
        assert!(matches!(
            po.click((next[0] + 2.0, next[1] + 2.0), 0, 10),
            Action::Button(101)
        ));

        // Malformed extra rejection
        assert!(State::open("computercraft:printer", &[1]).unwrap().is_err());
    }
    #[test]
    fn printout_retains_colored_document_and_bounds_page_buttons() {
        let mut state = State::open("computercraft:printout", &[]).unwrap().unwrap();
        let text = "First page               ";
        let next = "Second page              ";
        let colors = "0123456789abcdef012345678";
        let lines: Vec<_> = (0..42)
            .map(|i| (if i < 21 { text } else { next }, colors))
            .collect();
        state.sync_printout("Manual", lines.iter().copied());
        assert_eq!(state.document_title, "Manual");
        assert_eq!(state.page_count(), 2);
        assert_eq!(state.document_lines[21].0, next);
        let [x, y, _, _] = state.button_rect(1);
        assert!(matches!(
            state.click((x + 1.0, y + 1.0), 0, 8),
            Action::Button(101)
        ));
        state.set_data(0, 1);
        assert!(matches!(
            state.click((x + 1.0, y + 1.0), 0, 8),
            Action::Consumed
        ));
        state.sync_printout("", std::iter::empty());
        assert_eq!(state.page_count(), 1);
        assert_eq!(state.current_page, 0);
        state.sync_printout("Bad", [("short", "f")]);
        assert!(state.document_lines.is_empty());
    }
    #[test]
    fn clipboard_uses_craftos_charset_and_always_emits_paste_even_one_byte() {
        let mut state = State::open("computercraft:computer", &terminal_extra(false))
            .unwrap()
            .unwrap();
        state.focused = true;
        let Action::Send(channel, bytes) = state.paste("A", 8) else {
            panic!("missing clipboard packet")
        };
        assert_eq!(channel, PASTE_EVENT_CHANNEL);
        assert_eq!(bytes, [8, 1, 65]);
        let Action::Send(_, bytes) = state.paste("\u{2665}\t\u{1fb00}\u{7121}\nignored", 8) else {
            panic!("missing craftos clipboard")
        };
        assert_eq!(bytes, [8, 3, 3, 9, 129]);
        let Action::Send(_, bytes) = state.paste(&"a".repeat(600), 8) else {
            panic!("missing bounded paste")
        };
        let mut r = Reader::new(&bytes);
        assert_eq!(r.varint().unwrap(), 8);
        assert_eq!(r.byte_array(512).unwrap().len(), 512);
        assert_eq!(r.remaining(), 0);
        state.focused = false;
        assert!(matches!(state.paste("A", 8), Action::Ignored));
    }

    fn uploading_computer(max_size: i32) -> State {
        let mut state = State::open("computercraft:computer", &terminal_extra(false))
            .unwrap()
            .unwrap();
        state.upload_max_size = max_size;
        state
    }

    fn slice_flag_and_file(packet: &Action) -> (u8, u8, usize) {
        let Action::Send(_, data) = packet else {
            panic!("expected a send action");
        };
        let mut r = Reader::new(data);
        r.varint().unwrap();
        r.uuid().unwrap();
        let flag = r.u8().unwrap();
        assert_eq!(r.varint().unwrap(), 1);
        let file = r.u8().unwrap();
        let offset = r.varint().unwrap() as usize;
        (flag, file, offset)
    }

    #[test]
    fn upload_rejects_empty_and_more_than_32_files() {
        let mut state = uploading_computer(100_000);
        assert!(state.upload_files(8, 1, &[]).is_err());
        let files = (0..33)
            .map(|index| (format!("f{index}.lua"), vec![1u8]))
            .collect::<Vec<_>>();
        assert!(state.upload_files(8, 1, &files).is_err());
        let accepted = state.upload_files(8, 1, &files[..32]).unwrap();
        assert_eq!(accepted.len(), 1 + 32);
    }

    #[test]
    fn upload_filename_limit_counts_utf16_units_and_rejects_empty_names() {
        let mut state = uploading_computer(100_000);
        assert!(
            state
                .upload_files(8, 1, &[("x".repeat(128), vec![1])])
                .is_ok()
        );
        assert!(
            state
                .upload_files(8, 1, &[("x".repeat(129), vec![1])])
                .is_err()
        );
        assert!(
            state
                .upload_files(8, 1, &[("\u{1F600}".repeat(64), vec![1])])
                .is_ok()
        );
        assert!(
            state
                .upload_files(8, 1, &[("\u{1F600}".repeat(65), vec![1])])
                .is_err()
        );
        assert!(state.upload_files(8, 1, &[(String::new(), vec![1])]).is_err());
    }

    #[test]
    fn upload_total_size_is_summed_across_files_against_the_server_limit() {
        let mut state = uploading_computer(4);
        let over = [("a".to_string(), vec![0; 2]), ("b".to_string(), vec![0; 3])];
        assert!(state.upload_files(8, 1, &over).is_err());
        let exact = [("a".to_string(), vec![0; 2]), ("b".to_string(), vec![0; 2])];
        assert!(state.upload_files(8, 1, &exact).is_ok());
        state.upload_max_size = 0;
        assert!(state.upload_files(8, 1, &exact).is_err());
    }

    #[test]
    fn upload_slices_over_several_files_stay_under_30_kib_and_only_the_final_one_is_last() {
        let mut state = uploading_computer(100_000);
        let first = vec![7u8; 40_000];
        let second = vec![9u8; 50_000];
        let packets = state
            .upload_files(
                8,
                5,
                &[("a.lua".into(), first.clone()), ("b.lua".into(), second.clone())],
            )
            .unwrap();
        let slice_size = 30 * 1024 - 64;
        assert_eq!(
            packets.len(),
            1 + first.len().div_ceil(slice_size) + second.len().div_ceil(slice_size)
        );
        for packet in &packets {
            let Action::Send(_, data) = packet else {
                panic!("expected a send action");
            };
            assert!(data.len() < 30 * 1024);
        }
        let slices = &packets[1..];
        for (index, packet) in slices.iter().enumerate() {
            let (flag, _, _) = slice_flag_and_file(packet);
            assert_eq!(flag, if index + 1 == slices.len() { 2 } else { 0 });
        }
        let (_, first_file, first_offset) = slice_flag_and_file(&slices[0]);
        assert_eq!((first_file, first_offset), (0, 0));
        let (_, last_file, last_offset) = slice_flag_and_file(slices.last().unwrap());
        assert_eq!(last_file, 1);
        assert_eq!(last_offset, (second.len().div_ceil(slice_size) - 1) * slice_size);
    }

    #[test]
    fn upload_of_only_empty_files_sends_metadata_with_the_last_flag_and_no_slices() {
        let mut state = uploading_computer(10);
        let packets = state
            .upload_files(8, 6, &[("empty.lua".into(), Vec::new())])
            .unwrap();
        assert_eq!(packets.len(), 1);
        let Action::Send(_, metadata) = &packets[0] else {
            panic!("missing metadata");
        };
        let mut r = Reader::new(metadata);
        r.varint().unwrap();
        r.uuid().unwrap();
        assert_eq!(r.u8().unwrap(), 3);
    }

    #[test]
    fn cc_disk_drive_places_disk_before_player_inventory_and_hotbar() {
        // DiskDriveMenu and DiskDriveScreen.
        let state = State::open("computercraft:disk_drive", &[]).unwrap().unwrap();
        assert_eq!(state.variant.size(), (176.0, 166.0));
        assert_eq!(state.wire_slot_count(), 37);
        for (wire, slot, point) in [
            (0, 300, (80.0, 35.0)),
            (1, 9, (8.0, 84.0)),
            (27, 35, (152.0, 120.0)),
            (28, 0, (8.0, 142.0)),
            (36, 8, (152.0, 142.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.slot_position(slot), Some(point));
        }
        assert_eq!(state.incoming_slot(37), None);
        assert!(State::open("computercraft:disk_drive", &[0]).unwrap().is_err());
    }

    #[test]
    fn cc_printer_orders_trays_and_only_data_zero_shows_the_page() {
        // PrinterMenu and PrinterScreen.
        let mut state = State::open("computercraft:printer", &[]).unwrap().unwrap();
        assert_eq!(state.variant.size(), (176.0, 166.0));
        for (wire, slot, point) in [
            (0, 300, (13.0, 35.0)),
            (1, 301, (61.0, 22.0)),
            (6, 306, (151.0, 22.0)),
            (7, 307, (61.0, 49.0)),
            (12, 312, (151.0, 49.0)),
            (13, 9, (8.0, 84.0)),
            (39, 35, (152.0, 120.0)),
            (40, 0, (8.0, 142.0)),
            (48, 8, (152.0, 142.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.slot_position(slot), Some(point));
        }
        assert_eq!(state.incoming_slot(49), None);
        state.set_data(1, 1);
        assert_eq!(state.printing_overlay(), None);
        state.set_data(0, -1);
        assert_eq!(state.printing_overlay(), Some([34.0, 21.0, 25.0, 45.0]));
        state.set_data(0, 0);
        assert_eq!(state.printing_overlay(), None);
        assert!(State::open("computercraft:printer", &[0]).unwrap().is_err());
    }

    #[test]
    fn cc_turtle_syncs_upgrade_slots_selection_and_sidebar_packets() {
        // TurtleMenu, TurtleScreen, ComputerSidebar and ComputerActionServerMessage.
        let id = "computercraft:turtle";
        let mut extra = terminal_extra_with_size(false, 39, 13);
        extra[0] = 1; // Advanced family.
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_eq!(state.family, 1);
        assert_eq!(state.variant.size(), (295.0, 217.0));
        for (wire, slot, point) in [
            (0, 300, (193.0, 135.0)),
            (15, 315, (247.0, 189.0)),
            (16, 9, (25.0, 135.0)),
            (43, 0, (25.0, 193.0)),
            (51, 8, (169.0, 193.0)),
            (52, 316, (271.0, 135.0)),
            (53, 317, (271.0, 153.0)),
        ] {
            assert_eq!(state.incoming_slot(wire), Some(slot));
            assert_eq!(state.slot_position(slot), Some(point));
        }
        assert_eq!(state.incoming_slot(54), None);
        let nodes = state.nodes((0.0, 0.0));
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[2].rect, [27.0, 10.0, 234.0, 117.0]);
        state.set_data(1, 6);
        assert_eq!(state.turtle_selection(), Some([226.0, 150.0, 22.0, 22.0]));
        assert!(matches!(
            state.click((5.0, 14.0), 0, 8),
            Action::Send("computercraft:computer_action", bytes) if bytes == [8, 1]
        ));
        state.set_data(0, 1);
        assert!(matches!(
            state.click((5.0, 14.0), 0, 8),
            Action::Send("computercraft:computer_action", bytes) if bytes == [8, 2]
        ));
        assert!(matches!(
            state.click((5.0, 30.0), 0, 8),
            Action::Send("computercraft:computer_action", bytes) if bytes == [8, 0]
        ));
        assert!(matches!(
            state.click((34.0, 20.0), 0, 8),
            Action::Send("computercraft:mouse_event", bytes) if bytes == [8, 0, 1, 2, 2]
        ));
        assert!(State::open(id, &[]).unwrap().is_err());
        assert!(State::open(id, &extra[..extra.len() - 1]).unwrap().is_err());
        extra[0] = 3;
        assert!(State::open(id, &extra).unwrap().is_err());
        extra[0] = 1;
        extra.push(0);
        assert!(State::open(id, &extra).unwrap().is_err());
    }

    #[test]
    fn cc_pocket_no_term_syncs_hidden_hotbar_and_routes_keyboard_without_mouse() {
        // ComputerMenuWithoutInventory, InvisibleSlot and NoTermComputerScreen.
        let id = "computercraft:pocket_computer_no_term";
        let mut extra = terminal_extra(false);
        let display = extra.len() - 3;
        drop(extra.splice(display..display + 1, [1, 42, 0, 0]));
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_eq!(state.display_stack, Some(Stack::new(42, 1)));
        assert_eq!(state.wire_slot_count(), 9);
        for slot in 0..9 {
            assert_eq!(state.incoming_slot(slot), Some(slot));
        }
        assert_eq!(state.incoming_slot(9), None);
        assert!(state.hides_inventory());
        assert!(state.nodes((0.0, 0.0)).is_empty());
        assert!(matches!(state.click((15.0, 20.0), 0, 10), Action::Consumed));
        assert!(matches!(
            state.key(KeyCode::Enter, 10),
            Action::Send("computercraft:key_event", bytes) if bytes == [10, 0, 0, 0, 1, 1]
        ));
        assert!(State::open(id, &[]).unwrap().is_err());
        assert!(State::open(id, &extra[..extra.len() - 1]).unwrap().is_err());
        extra.push(0);
        assert!(State::open(id, &extra).unwrap().is_err());
    }

    #[test]
    fn cc_lectern_reads_signed_position_after_computer_data_and_hides_the_terminal() {
        // PocketComputerLecternMenu.Data, AbstractComputerMenu and PocketComputerLecternScreen.
        let id = "computercraft:pocket_computer_lectern";
        let mut extra = terminal_extra(false);
        let pos = [-26, -8, 172];
        extra.extend_from_slice(&[0xff, 0xff, 0xf9, 0x80, 0x00, 0x0a, 0xcf, 0xf8]);
        let mut state = State::open(id, &extra).unwrap().unwrap();
        assert_eq!(state.lectern_pos, Some(pos));
        assert_eq!(state.upload_max_size, 1024);
        assert_eq!(state.incoming_slot(8), Some(8));
        state.set_data(0, 1);
        state.set_data(1, 14);
        assert!(state.is_on);
        assert_eq!(state.selected_slot, 0);
        assert!(state.nodes((0.0, 0.0)).is_empty());
        assert!(matches!(state.click((15.0, 20.0), 0, 10), Action::Consumed));
        assert!(State::open(id, &[]).unwrap().is_err());
        assert!(State::open(id, &extra[..extra.len() - 1]).unwrap().is_err());
        extra.push(0);
        assert!(State::open(id, &extra).unwrap().is_err());
    }
}
