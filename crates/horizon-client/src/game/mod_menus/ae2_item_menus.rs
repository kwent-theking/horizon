//! Quartz Cutting Knife name entry for AE2 19.2.18.

use super::ae2::Click;
use super::ae2_machines::{contains, gui_action, text_field};
use horizon_client::hud::{HudAtlas, HudBatch};
use winit::keyboard::KeyCode;

pub(super) const NAME_FIELD: [f32; 4] = [21.0, 25.0, 90.0, 12.0];
const MAX_NAME_UNITS: usize = 32;

pub(super) struct QuartzKnife {
    pub(super) name: String,
    pub(super) focused: bool,
    cursor: usize,
    select_all: bool,
}

impl Default for QuartzKnife {
    fn default() -> Self {
        Self {
            name: String::new(),
            focused: true,
            cursor: 0,
            select_all: false,
        }
    }
}

impl QuartzKnife {
    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if button > 1 {
            return Click::Ignored;
        }
        self.focused = contains(NAME_FIELD, point);
        self.select_all = false;
        if self.focused {
            self.cursor = self.name.len();
            Click::Consumed
        } else {
            Click::Ignored
        }
    }

    pub(super) fn input(&mut self, text: &str, window: i32) -> Click {
        let mut units = if self.select_all {
            0
        } else {
            self.name.encode_utf16().count()
        };
        let text: String = text
            .chars()
            .filter(|&ch| ch >= ' ' && ch != '\u{7f}' && ch != '\u{a7}')
            .take_while(|ch| {
                units += ch.len_utf16();
                units <= MAX_NAME_UNITS
            })
            .collect();
        if text.is_empty() {
            return Click::Consumed;
        }
        if self.select_all {
            self.clear();
        }
        self.name.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.update(window)
    }

    pub(super) fn key(&mut self, key: KeyCode, control: bool, window: i32) -> Click {
        let previous = self.name[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index);
        let next = self.name[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |ch| self.cursor + ch.len_utf8());
        match key {
            KeyCode::Escape => {
                self.focused = false;
                return Click::Ignored;
            }
            KeyCode::KeyA if control => {
                self.select_all = true;
                return Click::Consumed;
            }
            KeyCode::ArrowLeft => self.cursor = previous,
            KeyCode::ArrowRight => self.cursor = next,
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.name.len(),
            KeyCode::Backspace | KeyCode::Delete => {
                if self.select_all {
                    if self.name.is_empty() {
                        return Click::Consumed;
                    }
                    self.clear();
                } else if key == KeyCode::Backspace && previous < self.cursor {
                    self.name.replace_range(previous..self.cursor, "");
                    self.cursor = previous;
                } else if key == KeyCode::Delete && self.cursor < next {
                    self.name.replace_range(self.cursor..next, "");
                } else {
                    return Click::Consumed;
                }
                return self.update(window);
            }
            _ => return Click::Consumed,
        }
        self.select_all = false;
        Click::Consumed
    }

    pub(super) fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas, origin: (f32, f32)) {
        text_field(
            batch,
            atlas,
            origin,
            NAME_FIELD,
            &self.name,
            self.focused.then_some(self.cursor),
            self.focused && self.select_all,
        );
    }

    fn clear(&mut self) {
        self.name.clear();
        self.cursor = 0;
        self.select_all = false;
    }

    fn update(&self, window: i32) -> Click {
        gui_action(
            window,
            "setName",
            &serde_json::Value::from(&*self.name).to_string(),
        )
    }
}
