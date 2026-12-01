//! Slotless value editors for the Create Big Cannons 5.11.7 fuze items.

use horizon_client::{
    hud::{HudAtlas, HudBatch, rgba},
    net::CBC_ANIMATE_CHANNEL,
    widgets::{Kind, Node},
};
use horizon_protocol::{
    buf::{Reader, Writer},
    item::{Stack, decode_slot_767},
    packets::configuration::CustomPayload,
};
use serde_json::{Value, json};

pub(super) const SIZE: (f32, f32) = (179.0, 83.0);
pub(super) const PREVIEW: [f32; 4] = [185.0, 26.0, 80.0, 80.0];
const SELECTOR: [f32; 4] = [36.0, 29.0, 102.0, 18.0];
const CONFIRM: [f32; 4] = [146.0, 59.0, 18.0, 18.0];
const SET_CONTAINER_VALUE: i32 = 7;

#[derive(Clone, Copy)]
pub(super) enum Fuze {
    Timed,
    Proximity,
    DelayedImpact,
    DelayedInertia,
}

impl Fuze {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "createbigcannons:set_timed_fuze" => Self::Timed,
            "createbigcannons:set_proximity_fuze" => Self::Proximity,
            "createbigcannons:set_delayed_impact_fuze" => Self::DelayedImpact,
            "createbigcannons:set_delayed_inertia_fuze" => Self::DelayedInertia,
            _ => return None,
        })
    }

    fn bounds(self) -> (i32, i32) {
        match self {
            Self::Proximity => (1, 32),
            _ => (0, 99),
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Timed => "Timed Fuze",
            Self::Proximity => "Proximity Fuze",
            Self::DelayedImpact => "Delayed Impact Fuze",
            Self::DelayedInertia => "Delayed Inertia Fuze",
        }
    }
}

pub(in crate::game) struct State {
    fuze: Fuze,
    state: i32,
    server_value: i32,
    preview: Option<Stack>,
    update_in: Option<u8>,
}

impl State {
    pub(super) fn open(fuze: Fuze, extra: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(extra);
        let server_value = reader.varint().ok()?;
        let preview = decode_slot_767(&mut reader).ok()??;
        if reader.remaining() != 0 {
            return None;
        }
        let state = match fuze {
            Fuze::Timed => server_value / 5,
            Fuze::Proximity => server_value,
            _ => server_value.saturating_sub(1),
        };
        let (min, max) = fuze.bounds();
        Some(Self {
            fuze,
            state: state.clamp(min, max),
            server_value,
            preview: Some(preview),
            update_in: Some(20),
        })
    }

    fn value(&self) -> i32 {
        match self.fuze {
            Fuze::Timed => (self.state * 5).max(1),
            Fuze::Proximity => self.state,
            _ => self.state + 1,
        }
    }

    fn label(&self) -> String {
        let value = self.value();
        match self.fuze {
            Fuze::Proximity => format!("{value} blocks"),
            _ => format!("{} s, {} ticks", value / 20, value % 20),
        }
    }

    pub(super) fn preview(&self) -> &Option<Stack> {
        &self.preview
    }

    pub(super) fn set_data(&mut self, index: i32, value: i32) {
        if index == 0 {
            self.server_value = value;
        }
    }

    pub(super) fn status(&self) -> Value {
        json!({ "value": self.value(), "server_value": self.server_value })
    }

    pub(super) fn tick(&mut self) -> bool {
        match self.update_in {
            Some(1) => {
                self.update_in = None;
                true
            }
            Some(ticks) => {
                self.update_in = Some(ticks - 1);
                false
            }
            None => false,
        }
    }

    pub(super) fn payload(&self) -> CustomPayload {
        let mut writer = Writer::new();
        writer.varint(SET_CONTAINER_VALUE);
        writer.varint(self.value());
        CustomPayload {
            channel: CBC_ANIMATE_CHANNEL.into(),
            data: writer.data,
        }
    }

    fn adjust(&mut self, state: i32) {
        let (min, max) = self.fuze.bounds();
        let state = state.clamp(min, max);
        if self.state != state {
            self.state = state;
            self.update_in = Some(20);
        }
    }

    pub(super) fn scroll(&mut self, point: (f32, f32), delta: f32, shift: bool) -> bool {
        if !contains(SELECTOR, point) || !delta.is_finite() || delta == 0.0 {
            return false;
        }
        let direction = delta.signum() as i32;
        let mut state = self.state + direction * if shift { 5 } else { 1 };
        if shift {
            state -= state % 5;
        }
        self.adjust(state);
        true
    }

    pub(super) fn select(&mut self, point: (f32, f32)) -> bool {
        if !contains(SELECTOR, point) {
            return false;
        }
        let fraction = (point.0 - SELECTOR[0]) / (SELECTOR[2] - 1.0);
        let (min, max) = self.fuze.bounds();
        self.adjust(min + (fraction * (max - min) as f32).round() as i32);
        true
    }

    pub(super) fn confirm_at(point: (f32, f32)) -> bool {
        contains(CONFIRM, point)
    }

    pub(super) fn preview_at(point: (f32, f32)) -> bool {
        contains(PREVIEW, point)
    }

    fn fraction(&self) -> f32 {
        let (min, max) = self.fuze.bounds();
        (self.state - min) as f32 / (max - min) as f32
    }

    pub(super) fn nodes(&self, (x, y): (f32, f32)) -> Vec<Node> {
        let absolute = |[left, top, w, h]: [f32; 4]| [x + left, y + top, w, h];
        vec![
            Node {
                id: "cbc-fuze-value".into(),
                kind: Kind::Slider {
                    value: self.fraction(),
                    track: [x + SELECTOR[0], SELECTOR[2] - 1.0],
                },
                label: Some(self.label()),
                rect: absolute(SELECTOR),
                enabled: true,
            },
            Node {
                id: "cbc-fuze-confirm".into(),
                kind: Kind::Button,
                label: Some("OK".into()),
                rect: absolute(CONFIRM),
                enabled: true,
            },
        ]
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (x, y): (f32, f32),
        title: &str,
    ) {
        let edge = rgba(92, 104, 117, 255);
        let text = rgba(235, 241, 248, 255);
        let accent = rgba(121, 201, 187, 255);
        batch.fill(atlas, x, y, SIZE.0, SIZE.1, edge);
        batch.fill(
            atlas,
            x + 1.0,
            y + 1.0,
            SIZE.0 - 2.0,
            SIZE.1 - 2.0,
            rgba(27, 34, 43, 255),
        );
        let title = if title.is_empty() {
            self.fuze.title()
        } else {
            title
        };
        let centered = |text| x + (SIZE.0 - HudBatch::text_width(atlas, text)) * 0.5;
        batch.text(atlas, title, centered(title), y + 5.0, text, false);
        let label = self.label();
        batch.text(atlas, &label, centered(&label), y + 50.0, text, false);
        let [left, top, width, _] = SELECTOR;
        batch.fill(atlas, x + left, y + top + 6.0, width, 6.0, edge);
        let marker = x + left + self.fraction() * (width - 1.0);
        batch.fill(atlas, marker - 2.0, y + top + 2.0, 5.0, 14.0, accent);
        let [left, top, width, height] = CONFIRM;
        batch.fill(
            atlas,
            x + left,
            y + top,
            width,
            height,
            rgba(46, 83, 80, 255),
        );
        batch.text(atlas, "OK", x + left + 3.0, y + top + 5.0, text, false);
    }
}

fn contains([left, top, width, height]: [f32; 4], (x, y): (f32, f32)) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}
