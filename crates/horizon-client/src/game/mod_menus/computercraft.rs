//! ComputerCraft / CC:Tweaked menus (computers, pocket computers, turtle,
//! disk drive, printer, and printout).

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

pub(super) const COMPUTER_TERMINAL_CHANNEL: &str = "computercraft:computer_terminal";
pub(super) const UPLOAD_RESULT_CHANNEL: &str = "computercraft:upload_result";
const COMPUTER_ACTION_CHANNEL: &str = "computercraft:computer_action";
const KEY_EVENT_CHANNEL: &str = "computercraft:key_event";
const MOUSE_EVENT_CHANNEL: &str = "computercraft:mouse_event";
const PASTE_EVENT_CHANNEL: &str = "computercraft:paste_event";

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

    pub(super) fn hides_inventory(self) -> bool {
        matches!(self, Self::Printout)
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
            Self::Turtle => (298.0, 224.0),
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
    pub(super) is_on: bool,
    pub(super) selected_slot: i32,
    pub(super) is_printing: bool,
    pub(super) current_page: i32,
    pub(super) focused: bool,
    pub(super) last_upload_msg: Option<String>,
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

        if variant.has_terminal() && !extra.is_empty() {
            family = r.varint()?;
            terminal = Some(TerminalState::decode(&mut r)?);
            let _display_stack = decode_slot_767(&mut r)?;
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
            is_on: false,
            selected_slot: 0,
            is_printing: false,
            current_page: 0,
            focused: false,
            last_upload_msg: None,
        })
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
        if self.variant.hotbar_only() {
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
            (Variant::Printout, 0) => self.current_page = value.max(0),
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
            Variant::Printout => (own == 0).then_some((8.0, 8.0)),
            _ => None,
        }
    }

    pub(super) fn payload(&mut self, channel: &str, bytes: &[u8]) -> Result<bool> {
        let mut r = Reader::new(bytes);
        match channel {
            COMPUTER_TERMINAL_CHANNEL => {
                let _container_id = r.varint()?;
                self.terminal = Some(TerminalState::decode(&mut r)?);
                if r.remaining() != 0 {
                    return Err(Error::new("trailing computer_terminal bytes"));
                }
                Ok(true)
            }
            UPLOAD_RESULT_CHANNEL => {
                let _container_id = r.varint()?;
                let _result = r.varint()?;
                let msg = if r.bool()? {
                    Some(comp_text(&tag_to_json(&r.nbt()?)).resolve_legacy().plain())
                } else {
                    None
                };
                if r.remaining() != 0 {
                    return Err(Error::new("trailing upload_result bytes"));
                }
                self.last_upload_msg = msg;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn focused(&self) -> bool {
        self.focused
    }

    fn terminal_rect(&self) -> [f32; 4] {
        [14.0, 18.0, 220.0, 110.0]
    }

    fn buttons(&self) -> &'static [(&'static str, &'static str)] {
        match self.variant {
            Variant::Computer
            | Variant::PocketNoTerm
            | Variant::PocketLectern
            | Variant::Turtle => &[("on", "Power"), ("reboot", "Reboot"), ("terminate", "Term")],
            Variant::Printout => &[("prev", "Prev"), ("next", "Next")],
            _ => &[],
        }
    }

    fn button_rect(&self, idx: usize) -> [f32; 4] {
        let (w, _) = self.variant.size();
        [w - 64.0, 18.0 + idx as f32 * 18.0, 56.0, 15.0]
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
                return Action::Button(100 + self.current_page + 1);
            }
            return Action::Ignored;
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
            let cx = (((point.0 - rect[0]) / 4.2).floor() as i32 + 1).max(1);
            let cy = (((point.1 - rect[1]) / 6.0).floor() as i32 + 1).max(1);
            let mut w = Writer::new();
            w.varint(container_id);
            w.varint(0); // CLICK
            w.varint(i32::from(button) + 1);
            w.varint(cx);
            w.varint(cy);
            return Action::Send(MOUSE_EVENT_CHANNEL, w.data);
        }
        self.focused = false;
        Action::Ignored
    }

    pub(super) fn push_text(&mut self, text: &str, container_id: i32) -> Action {
        if !self.focused || !self.variant.has_terminal() || text.is_empty() {
            return Action::Ignored;
        }
        let bytes = text.as_bytes();
        let len = bytes.len().min(512);
        let mut w = Writer::new();
        w.varint(container_id);
        w.byte_array(&bytes[..len]);
        Action::Send(PASTE_EVENT_CHANNEL, w.data)
    }

    pub(super) fn key(&mut self, key: KeyCode, container_id: i32) -> Action {
        if !self.focused || !self.variant.has_terminal() {
            return Action::Ignored;
        }
        if key == KeyCode::Escape {
            self.focused = false;
            return Action::Ignored;
        }
        let glfw = match key {
            KeyCode::Enter => 257,
            KeyCode::Tab => 258,
            KeyCode::Backspace => 259,
            KeyCode::Delete => 261,
            KeyCode::ArrowRight => 262,
            KeyCode::ArrowLeft => 263,
            KeyCode::ArrowDown => 264,
            KeyCode::ArrowUp => 265,
            _ => return Action::Consumed,
        };
        let mut w = Writer::new();
        w.varint(container_id);
        w.varint(0); // KEY_DOWN
        w.i32(glfw);
        Action::Send(KEY_EVENT_CHANNEL, w.data)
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
            "lectern": self.lectern_pos,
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
                    enabled: true,
                }
            })
            .collect();
        if self.variant.has_terminal() {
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

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        title: &str,
        cursor: (f32, f32),
    ) {
        let (w, h) = self.variant.size();
        recessed_panel(batch, atlas, [ox, oy, w, h], 0xffc6c6c6);
        let heading = if title.is_empty() {
            self.variant.id()
        } else {
            title
        };
        batch.text(atlas, heading, ox + 8.0, oy + 6.0, 0xff404040, false);
        if self.variant.has_terminal() {
            let [tx, ty, tw, th] = self.terminal_rect();
            recessed_panel(batch, atlas, [ox + tx, oy + ty, tw, th], 0xff111111);
            let status_line = if self.is_on { "ON" } else { "OFF" };
            batch.text(
                atlas,
                status_line,
                ox + tx + 4.0,
                oy + ty + 4.0,
                0xff55ff55,
                false,
            );
        } else if self.variant == Variant::Printout {
            let line = format!("Page {}", self.current_page + 1);
            batch.text(atlas, &line, ox + 40.0, oy + 20.0, 0xff202020, false);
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
            batch.text(atlas, label, ox + x + 4.0, oy + y + 3.0, 0xff202020, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::buf::pack_block_pos;
    use horizon_world::nbt::Tag;

    fn terminal_extra(lectern: bool) -> Vec<u8> {
        let mut w = Writer::new();
        w.varint(0); // family
        // TerminalState
        w.varint(51);
        w.varint(19);
        w.varint(0);
        w.varint(0);
        w.bool(true);
        w.u8(0);
        w.byte_array(&[]);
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

        let mut up = Writer::new();
        up.varint(10);
        up.varint(0);
        up.bool(true);
        up.nbt(&Tag::String("Uploaded".into()));
        assert!(comp.payload(UPLOAD_RESULT_CHANNEL, &up.data).unwrap());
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
}
