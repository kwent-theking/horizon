//! Fixed-slot AE2 19.2.18 machine screens and the shared priority submenu.

use super::ae2::{Click, inventory_locator_slot};
use super::ae2_item_menus::{NAME_FIELD, QuartzKnife};
use super::ae2_network_machines::{SpatialAnchor, VibrationChamber};
use super::ae2_processing::{Kind as ProcessingKind, Processing};
use horizon_client::hud::{HudAtlas, HudBatch};
use horizon_client::items::ItemStack;
use horizon_client::text::{Text, format_translation};
use horizon_client::widgets::{Kind as WidgetKind, Node};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer},
};
use serde_json::{Value, json};
use winit::keyboard::KeyCode;

const GUI_SYNC: &str = "ae2:";
const SWITCH_GUI: &str = "ae2:switch_guis";
const PRIORITY_ID: &str = "ae2:priority";
const TAB: [f32; 4] = [152.0, -5.0, 20.0, 20.0];
const MODE: [f32; 4] = [129.0, 53.0, 16.0, 16.0];
pub(super) const UNIT: [f32; 4] = [-18.0, 6.0, 16.0, 16.0];
const WIRELESS_PANEL: [f32; 4] = [174.0, 0.0, 31.0, 92.0];
const PRIORITY_FIELD: [f32; 4] = [60.0, 55.0, 61.0, 12.0];
const STEPS: [i32; 4] = [1, 10, 100, 1000];
const STACK_STEPS: [i32; 4] = [1, 16, 32, 64];
pub(super) const INK: u32 = 0xff404040;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Drive,
    MeChest,
    SkyChest,
    WirelessAccessPoint,
    Condenser,
    SpatialIo,
    QuantumLinkChamber,
    SpatialAnchor,
    VibrationChamber,
    Processing(ProcessingKind),
    NetworkTool,
    QuartzKnife,
    Priority,
}

impl Kind {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "ae2:drive" => Self::Drive,
            "ae2:me_chest" => Self::MeChest,
            "ae2:skychest" => Self::SkyChest,
            "ae2:wireless_access_point" => Self::WirelessAccessPoint,
            "ae2:condenser" => Self::Condenser,
            "ae2:spatialioport" => Self::SpatialIo,
            "ae2:qnb" => Self::QuantumLinkChamber,
            "ae2:spatialanchor" => Self::SpatialAnchor,
            "ae2:vibrationchamber" => Self::VibrationChamber,
            "ae2:inscriber" => Self::Processing(ProcessingKind::Inscriber),
            "ae2:molecular_assembler" => Self::Processing(ProcessingKind::MolecularAssembler),
            "ae2:ioport" => Self::Processing(ProcessingKind::IoPort),
            "ae2:networktool" => Self::NetworkTool,
            "ae2:quartzknife" => Self::QuartzKnife,
            PRIORITY_ID => Self::Priority,
            _ => return None,
        })
    }

    pub(super) fn own_slots(self) -> usize {
        match self {
            Self::Drive => 10,
            Self::MeChest => 1,
            Self::SkyChest => 36,
            Self::WirelessAccessPoint => 3,
            Self::Condenser => 3,
            Self::SpatialIo => 2,
            Self::QuantumLinkChamber => 1,
            Self::SpatialAnchor | Self::Priority => 0,
            Self::VibrationChamber => VibrationChamber::OWN_SLOTS,
            Self::Processing(kind) => kind.own_slots(),
            Self::NetworkTool => 9,
            Self::QuartzKnife => 2,
        }
    }

    pub(super) fn has_inventory(self) -> bool {
        !matches!(self, Self::Priority | Self::SpatialAnchor)
    }

    fn assets(self) -> (&'static str, &'static str, &'static str, f32) {
        match self {
            Self::Drive => ("ae2:guis/drive", "gui.ae2.Drive", "ME Drive", 201.0),
            Self::MeChest => ("ae2:guis/me_chest", "gui.ae2.MEChest", "ME Chest", 168.0),
            Self::SkyChest => ("ae2:guis/skychest", "gui.ae2.SkyChest", "Sky Chest", 187.0),
            Self::WirelessAccessPoint => (
                "ae2:guis/wireless_access_point",
                "gui.ae2.Wireless",
                "Wireless Access Point",
                168.0,
            ),
            Self::Condenser => (
                "ae2:guis/condenser",
                "gui.ae2.Condenser",
                "Matter Condenser",
                199.0,
            ),
            Self::SpatialIo => (
                "ae2:guis/spatialio",
                "gui.ae2.SpatialIOPort",
                "Spatial I/O Port",
                199.0,
            ),
            Self::QuantumLinkChamber => (
                "ae2:guis/me_chest",
                "gui.ae2.QuantumLinkChamber",
                "Quantum Link Chamber",
                168.0,
            ),
            Self::SpatialAnchor => (
                "ae2:guis/spatialanchor",
                "gui.ae2.SpatialAnchor",
                "Spatial Anchor",
                100.0,
            ),
            Self::VibrationChamber => (
                "ae2:guis/vibchamber",
                "gui.ae2.VibrationChamber",
                "Vibration Chamber",
                168.0,
            ),
            Self::Processing(kind) => kind.assets(),
            Self::NetworkTool => (
                "ae2:guis/toolbox",
                "gui.ae2.NetworkTool",
                "Network Tool",
                168.0,
            ),
            Self::QuartzKnife => (
                "ae2:guis/quartzknife",
                "gui.ae2.QuartzCuttingKnife",
                "Quartz Cutting Knife",
                186.0,
            ),
            Self::Priority => ("ae2:guis/priority", "gui.ae2.Priority", "Priority", 125.0),
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Output {
    #[default]
    Trash,
    MatterBalls,
    Singularity,
}

impl Output {
    fn from_wire(ordinal: i16) -> Result<Self> {
        match ordinal {
            0 => Ok(Self::Trash),
            1 => Ok(Self::MatterBalls),
            2 => Ok(Self::Singularity),
            _ => Err(Error::new("invalid AE2 condenser mode")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Trash => "TRASH",
            Self::MatterBalls => "MATTER_BALLS",
            Self::Singularity => "SINGULARITY",
        }
    }

    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Trash => ("gui.tooltips.ae2.Trash", "Destroy Items"),
            Self::MatterBalls => ("item.ae2.matter_ball", "Matter Balls"),
            Self::Singularity => ("item.ae2.singularity", "Singularity"),
        }
    }

    fn icon(self) -> ([f32; 2], &'static str) {
        match self {
            Self::Trash => ([0.0, 112.0], "X"),
            Self::MatterBalls => ([16.0, 112.0], "M"),
            Self::Singularity => ([32.0, 112.0], "S"),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Condenser {
    required: i64,
    stored: i64,
    output: Output,
}

#[derive(Clone, Copy, Default)]
struct Spatial {
    stored: i64,
    maximum: i64,
    required: i64,
    efficiency: i64,
    size: [i32; 3],
    forge_units: bool,
}

#[derive(Clone, Copy, Default)]
struct WirelessAccessPoint {
    range: i64,
    drain: i64,
    forge_units: bool,
}

struct Priority {
    value: i32,
    text: String,
    cursor: usize,
    replace: bool,
    focused: bool,
}

impl Priority {
    fn from_open_data(extra: &[u8]) -> Result<Self> {
        let mut reader = Reader::new(extra);
        match reader.string(256)?.as_str() {
            "appeng.menu.locator.BlockEntityLocator" => {
                reader.i64()?;
            }
            "appeng.menu.locator.PartLocator" => {
                reader.i64()?;
                if reader.bool()? && reader.u8()? > 5 {
                    return Err(Error::new("invalid AE2 priority host side"));
                }
            }
            _ => return Err(Error::new("unknown AE2 priority host locator")),
        }
        reader.bool()?; // Returned from a submenu.
        let value = reader.varint()?;
        no_trailing(&reader)?;
        let text = value.to_string();
        Ok(Self {
            value,
            cursor: text.len(),
            text,
            replace: false,
            focused: true,
        })
    }

    fn update(&mut self, window: i32) -> Click {
        let Ok(value) = self.text.parse::<i32>() else {
            return Click::Consumed;
        };
        if value == self.value {
            return Click::Consumed;
        }
        self.value = value;
        gui_action(window, "setPriority", &value.to_string())
    }

    fn input(&mut self, input: &str, window: i32) -> Click {
        if input.is_empty()
            || !input
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'-')
        {
            return Click::Consumed;
        }
        let mut text = if self.replace {
            String::new()
        } else {
            self.text.clone()
        };
        let cursor = if self.replace { 0 } else { self.cursor };
        if text.len() + input.len() > 11 {
            return Click::Consumed;
        }
        text.insert_str(cursor, input);
        if !editable_priority(&text) {
            return Click::Consumed;
        }
        self.text = text;
        self.cursor = cursor + input.len();
        self.replace = false;
        self.update(window)
    }

    fn key(&mut self, key: KeyCode, control: bool, window: i32) -> Click {
        match key {
            KeyCode::Enter | KeyCode::NumpadEnter => {
                return if self.text.parse::<i32>().is_ok() {
                    switch(None)
                } else {
                    Click::Consumed
                };
            }
            KeyCode::Escape => {
                self.focused = false;
                return Click::Ignored;
            }
            KeyCode::KeyA if control => self.replace = true,
            KeyCode::Home | KeyCode::ArrowLeft | KeyCode::End | KeyCode::ArrowRight => {
                self.cursor = match key {
                    KeyCode::Home => 0,
                    KeyCode::ArrowLeft => self.cursor.saturating_sub(1),
                    KeyCode::End => self.text.len(),
                    _ => (self.cursor + 1).min(self.text.len()),
                };
                self.replace = false;
            }
            KeyCode::Backspace | KeyCode::Delete => {
                if self.replace {
                    self.cursor = 0;
                    self.text.clear();
                    self.replace = false;
                } else if key == KeyCode::Backspace && self.cursor != 0 {
                    self.cursor -= 1;
                    self.text.remove(self.cursor);
                } else if key == KeyCode::Delete && self.cursor < self.text.len() {
                    self.text.remove(self.cursor);
                }
                return self.update(window);
            }
            _ => {}
        }
        Click::Consumed
    }

    fn step(&mut self, delta: i32, window: i32) -> Click {
        let value = self
            .text
            .parse::<i32>()
            .unwrap_or(self.value)
            .saturating_add(delta);
        self.text = value.to_string();
        self.cursor = self.text.len();
        self.replace = false;
        self.update(window)
    }
}

fn editable_priority(text: &str) -> bool {
    text.is_empty() || text == "-" || text.parse::<i32>().is_ok()
}

enum Contents {
    Storage,
    WirelessAccessPoint(WirelessAccessPoint),
    Condenser(Condenser),
    Spatial(Spatial),
    SpatialAnchor(SpatialAnchor),
    VibrationChamber(VibrationChamber),
    Processing(Processing),
    NetworkTool { facade_mode: bool },
    QuartzKnife(QuartzKnife),
    Priority(Priority),
}

pub(in crate::game) struct State {
    kind: Kind,
    contents: Contents,
    host_slot: Option<usize>,
}

impl State {
    pub(super) fn contains_extension(&self, point: (f32, f32)) -> bool {
        match &self.contents {
            Contents::WirelessAccessPoint(_) => contains(WIRELESS_PANEL, point),
            Contents::SpatialAnchor(data) => data.contains_extension(point),
            Contents::VibrationChamber(data) => data.contains_extension(point),
            _ => false,
        }
    }

    pub(super) fn open(kind: Kind, extra: &[u8]) -> Option<Self> {
        let contents = match kind {
            Kind::Drive | Kind::MeChest | Kind::SkyChest | Kind::QuantumLinkChamber => {
                Contents::Storage
            }
            Kind::WirelessAccessPoint => {
                Contents::WirelessAccessPoint(WirelessAccessPoint::default())
            }
            Kind::Condenser => Contents::Condenser(Condenser::default()),
            Kind::SpatialIo => Contents::Spatial(Spatial::default()),
            Kind::SpatialAnchor => Contents::SpatialAnchor(SpatialAnchor::default()),
            Kind::VibrationChamber => Contents::VibrationChamber(VibrationChamber::default()),
            Kind::Processing(kind) => Contents::Processing(Processing::new(kind)),
            Kind::NetworkTool => Contents::NetworkTool { facade_mode: false },
            Kind::QuartzKnife => Contents::QuartzKnife(QuartzKnife::default()),
            Kind::Priority => Contents::Priority(Priority::from_open_data(extra).ok()?),
        };
        let host_slot = if matches!(kind, Kind::NetworkTool | Kind::QuartzKnife) {
            Some(inventory_locator_slot(extra)?)
        } else {
            None
        };
        Some(Self {
            kind,
            contents,
            host_slot,
        })
    }

    pub(super) fn kind(&self) -> Kind {
        self.kind
    }

    pub(super) fn with_toolbox(mut self, slot: Option<usize>) -> Self {
        match &mut self.contents {
            Contents::VibrationChamber(data) => data.initialize_toolbox(slot),
            Contents::Processing(data) => data.initialize_toolbox(slot),
            _ => {}
        }
        self
    }

    pub(super) fn vibration_chamber(&self) -> Option<&VibrationChamber> {
        match &self.contents {
            Contents::VibrationChamber(data) => Some(data),
            _ => None,
        }
    }

    pub(super) fn processing(&self) -> Option<&Processing> {
        match &self.contents {
            Contents::Processing(data) => Some(data),
            _ => None,
        }
    }

    pub(super) fn slot_count(&self) -> usize {
        match &self.contents {
            Contents::VibrationChamber(data) => data.slot_count(),
            Contents::Processing(data) => data.slot_count(),
            _ => self.kind.own_slots(),
        }
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match &mut self.contents {
            Contents::VibrationChamber(data) => data.sync_contents_count(count),
            Contents::Processing(data) => data.sync_contents_count(count),
            _ => None,
        }
    }

    pub(super) fn set_toolbox_slot(&mut self, slot: Option<usize>) {
        match &mut self.contents {
            Contents::VibrationChamber(data) => data.set_toolbox_slot(slot),
            Contents::Processing(data) => data.set_toolbox_slot(slot),
            _ => {}
        }
    }

    pub(super) fn slot_locked(&self, internal: usize) -> bool {
        if self.host_slot == Some(if internal == 504 { 40 } else { internal }) {
            return true;
        }
        match &self.contents {
            Contents::VibrationChamber(data) => data.slot_locked(internal),
            Contents::Processing(data) => data.slot_locked(internal),
            _ => false,
        }
    }

    pub(super) fn size(&self) -> (f32, f32) {
        let width = if self.kind == Kind::SpatialAnchor {
            195.0
        } else {
            176.0
        };
        (width, self.kind.assets().3)
    }

    pub(super) fn slot_position(&self, slot: usize) -> Option<(f32, f32)> {
        if !self.kind.has_inventory() {
            return None;
        }
        let height = self.size().1;
        match slot {
            0..=8 => Some((8.0 + slot as f32 * 18.0, height - 26.0)),
            9..=35 => {
                let index = slot - 9;
                Some((
                    8.0 + (index % 9) as f32 * 18.0,
                    height - 84.0 + (index / 9) as f32 * 18.0,
                ))
            }
            300.. => {
                let index = slot - 300;
                match self.kind {
                    Kind::Drive if index < self.kind.own_slots() => Some((
                        71.0 + (index % 2) as f32 * 18.0,
                        14.0 + (index / 2) as f32 * 18.0,
                    )),
                    Kind::MeChest | Kind::QuantumLinkChamber if index == 0 => Some((80.0, 37.0)),
                    Kind::SkyChest if index < self.kind.own_slots() => Some((
                        8.0 + (index % 9) as f32 * 18.0,
                        18.0 + (index / 9) as f32 * 18.0,
                    )),
                    Kind::WirelessAccessPoint => [(80.0, 47.0), (179.0, 6.0), (179.0, 64.0)]
                        .get(index)
                        .copied(),
                    Kind::Condenser => [(51.0, 52.0), (105.0, 52.0), (101.0, 26.0)]
                        .get(index)
                        .copied(),
                    Kind::SpatialIo => [(52.0, 48.0), (113.0, 48.0)].get(index).copied(),
                    Kind::VibrationChamber => self.vibration_chamber()?.slot_position(index),
                    Kind::Processing(_) => self.processing()?.slot_position(index),
                    Kind::NetworkTool if index < self.kind.own_slots() => Some((
                        62.0 + (index % 3) as f32 * 18.0,
                        19.0 + (index / 3) as f32 * 18.0,
                    )),
                    Kind::QuartzKnife => [(94.0, 44.0), (134.0, 44.0)].get(index).copied(),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(super) fn apply_payload(
        &mut self,
        window: i32,
        channel: &str,
        bytes: &[u8],
    ) -> Result<bool> {
        if channel != GUI_SYNC
            || matches!(
                &self.contents,
                Contents::Storage | Contents::Priority(_) | Contents::QuartzKnife(_)
            )
        {
            return Ok(false);
        }
        let mut reader = Reader::new(bytes);
        if reader.varint()? != window {
            return Ok(false);
        }
        let length = reader.count(bytes.len())?;
        let mut fields = Reader::new(reader.bytes(length)?);
        no_trailing(&reader)?;

        match &mut self.contents {
            Contents::WirelessAccessPoint(data) => {
                let mut next = *data;
                while let Some(field) = sync_field(&mut fields)? {
                    match field {
                        1 => next.range = fields.i64()?,
                        2 => next.drain = fields.i64()?,
                        _ => {
                            return Err(Error::new(format!(
                                "unknown AE2 wireless access point field {field}"
                            )));
                        }
                    }
                }
                *data = next;
            }
            Contents::Condenser(data) => {
                let mut next = *data;
                while let Some(field) = sync_field(&mut fields)? {
                    match field {
                        0 => next.required = fields.i64()?,
                        1 => next.stored = fields.i64()?,
                        2 => next.output = Output::from_wire(fields.i16()?)?,
                        _ => {
                            return Err(Error::new(format!("unknown AE2 condenser field {field}")));
                        }
                    }
                }
                *data = next;
            }
            Contents::Spatial(data) => {
                let mut next = *data;
                while let Some(field) = sync_field(&mut fields)? {
                    match field {
                        0 => next.stored = fields.i64()?,
                        1 => next.maximum = fields.i64()?,
                        2 => next.required = fields.i64()?,
                        3 => next.efficiency = fields.i64()?,
                        31..=33 => next.size[(field - 31) as usize] = fields.i32()?,
                        _ => {
                            return Err(Error::new(format!(
                                "unknown AE2 spatial port field {field}"
                            )));
                        }
                    }
                }
                *data = next;
            }
            Contents::SpatialAnchor(data) => data.apply_sync(&mut fields)?,
            Contents::VibrationChamber(data) => data.apply_sync(&mut fields)?,
            Contents::Processing(data) => data.apply_sync(&mut fields)?,
            Contents::NetworkTool { facade_mode } => {
                let mut next = *facade_mode;
                while let Some(field) = sync_field(&mut fields)? {
                    if field != 1 {
                        return Err(Error::new(format!(
                            "unknown AE2 network tool field {field}"
                        )));
                    }
                    next = fields.bool()?;
                }
                *facade_mode = next;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn status(&self) -> Value {
        match &self.contents {
            Contents::Storage if self.kind == Kind::SkyChest => {
                json!({ "slots": self.kind.own_slots() })
            }
            Contents::Storage if self.kind == Kind::QuantumLinkChamber => {
                json!({ "singularity_slots": self.kind.own_slots() })
            }
            Contents::Storage => json!({ "cell_slots": self.kind.own_slots() }),
            Contents::WirelessAccessPoint(data) => json!({
                "range_x10": data.range,
                "drain_x100": data.drain,
                "display_unit": if data.forge_units { "FE" } else { "AE" }
            }),
            Contents::Condenser(data) => json!({
                "required_energy": data.required,
                "stored_power": data.stored,
                "output": data.output.name()
            }),
            Contents::Spatial(data) => json!({
                "stored_power_x100": data.stored,
                "max_power_x100": data.maximum,
                "required_power_x100": data.required,
                "efficiency_x100": data.efficiency,
                "region": data.size
            }),
            Contents::Priority(data) => json!({ "priority": data.value }),
            Contents::SpatialAnchor(data) => data.status(),
            Contents::VibrationChamber(data) => data.status(),
            Contents::Processing(data) => data.status(),
            Contents::NetworkTool { facade_mode } => json!({
                "host_slot": self.host_slot,
                "facade_mode": facade_mode,
            }),
            Contents::QuartzKnife(data) => json!({
                "host_slot": self.host_slot,
                "name": data.name,
            }),
        }
    }

    pub(super) fn focused(&self) -> bool {
        match &self.contents {
            Contents::Priority(data) => data.focused,
            Contents::QuartzKnife(data) => data.focused,
            _ => false,
        }
    }

    pub(super) fn input(&mut self, text: &str, window: i32) -> Click {
        match &mut self.contents {
            Contents::Priority(priority) if priority.focused => priority.input(text, window),
            Contents::QuartzKnife(data) if data.focused => data.input(text, window),
            _ => Click::Ignored,
        }
    }

    pub(super) fn key(&mut self, key: KeyCode, control: bool, window: i32) -> Click {
        match &mut self.contents {
            Contents::Priority(priority) if priority.focused => priority.key(key, control, window),
            Contents::QuartzKnife(data) if data.focused => data.key(key, control, window),
            _ => Click::Ignored,
        }
    }

    pub(super) fn click(
        &mut self,
        point: (f32, f32),
        button: u8,
        alternate: bool,
        window: i32,
    ) -> Click {
        match &mut self.contents {
            Contents::Storage
                if matches!(self.kind, Kind::Drive | Kind::MeChest)
                    && button == 0
                    && contains(TAB, point) =>
            {
                switch(Some(PRIORITY_ID))
            }
            Contents::Condenser(_) if button <= 1 && contains(MODE, point) => {
                config_button("condenser_output", button == 1)
            }
            Contents::Spatial(data) if button <= 1 && contains(UNIT, point) => {
                data.forge_units = !data.forge_units;
                Click::Consumed
            }
            Contents::WirelessAccessPoint(data) if button <= 1 && contains(UNIT, point) => {
                data.forge_units = !data.forge_units;
                Click::Consumed
            }
            Contents::SpatialAnchor(data) => data.click(point, button),
            Contents::VibrationChamber(data) => data.click(point, button),
            Contents::QuartzKnife(data) => data.click(point, button),
            Contents::Priority(priority) if button == 0 => {
                if contains(TAB, point) {
                    return switch(None);
                }
                if contains(PRIORITY_FIELD, point) {
                    priority.focused = true;
                    priority.replace = true;
                    return Click::Consumed;
                }
                if let Some((_, delta)) =
                    step_buttons(alternate).find(|(rect, _)| contains(*rect, point))
                {
                    return priority.step(delta, window);
                }
                Click::Ignored
            }
            _ => Click::Ignored,
        }
    }

    pub(super) fn nodes(&self, (ox, oy): (f32, f32), alternate: bool) -> Vec<Node> {
        let node = |id: &str, label: String, kind, [x, y, w, h]: [f32; 4]| Node {
            id: id.into(),
            kind,
            label: Some(label),
            rect: [ox + x, oy + y, w, h],
            enabled: true,
        };
        match self.kind {
            Kind::Drive | Kind::MeChest => vec![node(
                "ae2-open-priority",
                "Priority".into(),
                WidgetKind::Button,
                TAB,
            )],
            Kind::Condenser => vec![node(
                "ae2-condenser-mode",
                "Output mode".into(),
                WidgetKind::Button,
                MODE,
            )],
            Kind::SpatialIo => vec![node(
                "ae2-spatial-units",
                "Energy units".into(),
                WidgetKind::Button,
                UNIT,
            )],
            Kind::WirelessAccessPoint => vec![node(
                "ae2-wireless-units",
                "Energy units".into(),
                WidgetKind::Button,
                UNIT,
            )],
            Kind::SpatialAnchor => vec![
                node(
                    "ae2-anchor-units",
                    "Energy units".into(),
                    WidgetKind::Button,
                    UNIT,
                ),
                node(
                    "ae2-anchor-overlay",
                    "Overlay Mode".into(),
                    WidgetKind::Button,
                    SpatialAnchor::OVERLAY,
                ),
            ],
            Kind::VibrationChamber => vec![node(
                "ae2-vibration-units",
                "Energy units".into(),
                WidgetKind::Button,
                UNIT,
            )],
            Kind::SkyChest | Kind::QuantumLinkChamber | Kind::Processing(_) | Kind::NetworkTool => {
                Vec::new()
            }
            Kind::QuartzKnife => vec![node(
                "ae2-quartz-knife-name",
                "Name".into(),
                WidgetKind::Field,
                NAME_FIELD,
            )],
            Kind::Priority => {
                let mut nodes = vec![
                    node("ae2-priority-back", "Back".into(), WidgetKind::Button, TAB),
                    node(
                        "ae2-priority-value",
                        "Priority".into(),
                        WidgetKind::Field,
                        PRIORITY_FIELD,
                    ),
                ];
                nodes.extend(step_buttons(alternate).map(|(rect, delta)| {
                    node(
                        &format!("ae2-priority-step-{delta}"),
                        format!("{delta:+}"),
                        WidgetKind::Button,
                        rect,
                    )
                }));
                nodes
            }
        }
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin: (f32, f32),
        title: &str,
        inventory: &str,
        alternate: bool,
        translate: impl Fn(&str, &str) -> String,
    ) {
        let (ox, oy) = origin;
        let (sprite, title_key, fallback, height) = self.kind.assets();
        let size = self.size();
        if !draw_texture(batch, atlas, sprite, origin, [0.0, 0.0, size.0, size.1]) {
            let finish = if self.kind == Kind::SkyChest {
                0xffb9c2af
            } else {
                0xffc6c6c6
            };
            recessed_panel(batch, atlas, [ox, oy, size.0, size.1], finish);
            let own_slots = if matches!(self.kind, Kind::Processing(_)) {
                self.slot_count()
            } else {
                self.kind.own_slots()
            };
            for slot in (0..36).chain(300..300 + own_slots) {
                if let Some((x, y)) = self.slot_position(slot)
                    && x < size.0
                {
                    slot_frame(batch, atlas, ox + x, oy + y);
                }
            }
        }
        if self.kind == Kind::WirelessAccessPoint {
            let [x, y, w, h] = WIRELESS_PANEL;
            if !draw_texture(batch, atlas, sprite, (ox + x, oy + y), [203.0, 0.0, w, h]) {
                recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffc6c6c6);
                slot_frame(batch, atlas, ox + 179.0, oy + 6.0);
                slot_frame(batch, atlas, ox + 179.0, oy + 64.0);
                batch.text(atlas, "↓", ox + x + 12.0, oy + 41.0, INK, false);
            }
        }
        let name =
            if self.kind == Kind::Priority || title.is_empty() || title.starts_with("block.ae2.") {
                translate(title_key, fallback)
            } else {
                title.to_string()
            };
        let title_y = if self.kind == Kind::WirelessAccessPoint {
            7.0
        } else {
            6.0
        };
        let ink = if self.kind == Kind::SkyChest {
            0xff545e57
        } else {
            INK
        };
        panel_line(batch, atlas, origin, (8.0, title_y), &name, ink);
        if self.kind.has_inventory() {
            panel_line(batch, atlas, origin, (8.0, height - 95.0), inventory, ink);
        }

        match &self.contents {
            Contents::Storage => {
                if matches!(self.kind, Kind::Drive | Kind::MeChest) {
                    button_icon(batch, atlas, origin, TAB, ([144.0, 64.0], "P"));
                }
            }
            Contents::WirelessAccessPoint(data) => {
                if data.range > 0 {
                    let range = (data.range as f64 / 10.0).to_string();
                    let power = format!("{}/t", format_power(data.drain, data.forge_units));
                    for (key, fallback, value, y) in [
                        ("gui.ae2.WirelessRange", "Range: %s m", range, 20.0),
                        ("gui.ae2.PowerUsageRate", "Energy Usage: %s", power, 32.0),
                    ] {
                        let text =
                            format_translation(&translate(key, fallback), &[Text::literal(value)])
                                .plain();
                        let x = (88.0 - HudBatch::text_width(atlas, &text) * 0.5).max(7.0);
                        line(batch, atlas, origin, x, y, &text);
                    }
                }
                power_button(batch, atlas, origin, data.forge_units);
            }
            Contents::Condenser(data) => {
                let fraction = if data.required > 0 {
                    (data.stored as f64 / data.required as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let fill = (18.0 * fraction).floor();
                batch.fill(atlas, ox + 120.0, oy + 25.0, 6.0, 18.0, 0xff585858);
                if fill > 0.0
                    && !draw_texture(
                        batch,
                        atlas,
                        sprite,
                        (ox + 120.0, oy + 43.0 - fill),
                        [176.0, 18.0 - fill, 6.0, fill],
                    )
                {
                    batch.fill(atlas, ox + 120.0, oy + 43.0 - fill, 6.0, fill, 0xff6dadf3);
                }
                let (key, fallback) = data.output.label();
                line(batch, atlas, origin, 13.0, 81.0, &translate(key, fallback));
                button_icon(batch, atlas, origin, MODE, data.output.icon());
            }
            Contents::Spatial(data) => {
                let power = |amount| format_power(amount, data.forge_units);
                for (key, fallback, value, y) in [
                    (
                        "gui.ae2.StoredPower",
                        "Stored Power: %s",
                        power(data.stored),
                        21.0,
                    ),
                    (
                        "gui.ae2.MaxPower",
                        "Max Power: %s",
                        power(data.maximum),
                        31.0,
                    ),
                    (
                        "gui.ae2.RequiredPower",
                        "Required Power: %s",
                        power(data.required),
                        73.0,
                    ),
                    (
                        "gui.ae2.Efficiency",
                        "Efficiency: %s%%",
                        format!("{:.2}", data.efficiency as f64 / 100.0),
                        83.0,
                    ),
                ] {
                    let value =
                        format_translation(&translate(key, fallback), &[Text::literal(value)])
                            .plain();
                    line(batch, atlas, origin, 13.0, y, &value);
                }
                let size = if data.size.iter().all(|&size| size > 0) {
                    let dimensions = data.size.map(|size| Text::literal(size.to_string()));
                    format_translation(
                        &translate("gui.ae2.SCSSize", "SCS Size: %sx%sx%s"),
                        &dimensions,
                    )
                    .plain()
                } else {
                    translate("gui.ae2.SCSInvalid", "SCS Size: Invalid")
                };
                line(batch, atlas, origin, 13.0, 93.0, &size);
                power_button(batch, atlas, origin, data.forge_units);
            }
            Contents::SpatialAnchor(data) => data.draw(batch, atlas, origin, &translate),
            Contents::VibrationChamber(data) => data.draw_panels(batch, atlas, origin),
            Contents::Processing(_) | Contents::NetworkTool { .. } => {}
            Contents::QuartzKnife(data) => data.draw(batch, atlas, origin),
            Contents::Priority(priority) => {
                button_icon(batch, atlas, origin, TAB, ([96.0, 16.0], "<"));
                for (rect, delta) in step_buttons(alternate) {
                    button_label(batch, atlas, origin, rect, &format!("{delta:+}"));
                }
                text_field(
                    batch,
                    atlas,
                    origin,
                    PRIORITY_FIELD,
                    &priority.text,
                    priority.focused.then_some(priority.cursor),
                    priority.replace,
                );
                for (key, fallback, y) in [
                    (
                        "gui.ae2.PriorityInsertionHint",
                        "Insertion: Higher priority first",
                        98.0,
                    ),
                    (
                        "gui.ae2.PriorityExtractionHint",
                        "Extraction: Lower priority first",
                        110.0,
                    ),
                ] {
                    line(batch, atlas, origin, 8.0, y, &translate(key, fallback));
                }
            }
        }
    }

    pub(super) fn draw_machine_contents(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin: (f32, f32),
        slots: &[Option<ItemStack>],
    ) {
        if let Some(chamber) = self.vibration_chamber() {
            chamber.draw_fuel(batch, atlas, origin, slots);
        } else if let Some(processing) = self.processing() {
            processing.draw(batch, atlas, origin, slots);
        } else if self.kind == Kind::QuantumLinkChamber
            && slots.first().is_some_and(Option::is_none)
        {
            draw_texture(
                batch,
                atlas,
                "ae2:guis/states",
                (origin.0 + 80.0, origin.1 + 37.0),
                [240.0, 160.0, 16.0, 16.0],
            );
        }
    }
}

pub(super) fn sync_field(reader: &mut Reader<'_>) -> Result<Option<i16>> {
    let field = reader.i16()?;
    if field == -1 {
        // AE2 writes a VarInt(-1) after its fixed-width field indices.
        if reader.bytes(3)? != [0xff, 0xff, 0x0f] {
            return Err(Error::new("invalid AE2 GUI field terminator"));
        }
        no_trailing(reader)?;
        Ok(None)
    } else {
        Ok(Some(field))
    }
}

fn no_trailing(reader: &Reader<'_>) -> Result<()> {
    if reader.remaining() == 0 {
        Ok(())
    } else {
        Err(Error::new("trailing bytes in AE2 machine payload"))
    }
}

pub(super) fn format_power(raw: i64, forge_units: bool) -> String {
    let mut amount = raw as f64 / if forge_units { 50.0 } else { 100.0 };
    let mut prefix = "";
    for next in ["k", "M", "G", "T", "P", "E"] {
        if amount.abs() <= 1000.0 {
            break;
        }
        amount /= 1000.0;
        prefix = next;
    }
    let number = format!("{amount:.2}");
    format!(
        "{} {prefix}{}",
        number.trim_end_matches('0').trim_end_matches('.'),
        if forge_units { "FE" } else { "AE" }
    )
}

pub(super) fn config_button(setting: &str, backwards: bool) -> Click {
    let mut packet = Writer::new();
    packet.string(setting);
    packet.bool(backwards);
    Click::Send("ae2:config_button", packet.data)
}

pub(super) fn gui_action(window: i32, name: &str, json_value: &str) -> Click {
    let mut packet = Writer::new();
    packet.varint(window);
    packet.string(name);
    packet.bool(true);
    packet.string(json_value);
    Click::Send("ae2:gui_action", packet.data)
}

fn switch(target: Option<&str>) -> Click {
    let mut packet = Writer::new();
    packet.bool(target.is_some());
    if let Some(target) = target {
        packet.string(target);
    }
    Click::Send(SWITCH_GUI, packet.data)
}

fn step_buttons(alternate: bool) -> impl Iterator<Item = ([f32; 4], i32)> {
    let steps = if alternate { STACK_STEPS } else { STEPS };
    [30.0, 72.0]
        .into_iter()
        .zip([1, -1])
        .flat_map(move |(y, sign)| {
            [20.0, 48.0, 82.0, 120.0]
                .into_iter()
                .zip([22.0, 28.0, 32.0, 38.0])
                .zip(steps)
                .map(move |((x, w), step)| ([x, y, w, 20.0], sign * step))
        })
}

pub(super) fn contains([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    x <= px && px < x + w && y <= py && py < y + h
}

fn line(batch: &mut HudBatch, atlas: &HudAtlas, (ox, oy): (f32, f32), x: f32, y: f32, text: &str) {
    panel_line(batch, atlas, (ox, oy), (x, y), text, INK);
}

fn panel_line(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    (x, y): (f32, f32),
    text: &str,
    color: u32,
) {
    let first = batch.vertices.len();
    batch.text(atlas, text, ox + x, oy + y, color, false);
    batch.clip_since(first, ox + x, oy + y, ox + 169.0, oy + y + 10.0);
}

pub(super) fn recessed_panel(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    [x, y, w, h]: [f32; 4],
    color: u32,
) {
    batch.fill(atlas, x, y, w, h, 0xff515151);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, color);
}

pub(super) fn slot_frame(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    batch.fill(atlas, x - 1.0, y - 1.0, 18.0, 18.0, 0xffeeeeee);
    batch.fill(atlas, x - 1.0, y - 1.0, 17.0, 17.0, 0xff555555);
    batch.fill(atlas, x, y, 16.0, 16.0, 0xff8b8b8b);
}

pub(super) fn text_field(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    [rx, ry, w, h]: [f32; 4],
    text: &str,
    cursor: Option<usize>,
    select_all: bool,
) {
    let (x, y) = (ox + rx, oy + ry);
    let border = if cursor.is_some() {
        0xffeeeeee
    } else {
        0xff777777
    };
    batch.fill(atlas, x, y, w, h, border);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 0xff242424);
    let first = batch.vertices.len();
    let cursor_width = cursor.map_or(0.0, |cursor| HudBatch::text_width(atlas, &text[..cursor]));
    let text_x = x + 3.0 - (cursor_width - (w - 6.0)).max(0.0);
    if select_all {
        let width = HudBatch::text_width(atlas, text);
        batch.fill(atlas, text_x, y + 2.0, width, h - 4.0, 0xff385989);
    }
    batch.text(atlas, text, text_x, y + 2.0, 0xffeeeeee, false);
    if cursor.is_some() && !select_all {
        batch.fill(
            atlas,
            text_x + cursor_width,
            y + 2.0,
            1.0,
            h - 4.0,
            0xffeeeeee,
        );
    }
    batch.clip_since(first, x + 1.0, y + 1.0, x + w - 1.0, y + h - 1.0);
}

pub(super) fn power_button(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    origin: (f32, f32),
    forge_units: bool,
) {
    let icon = if forge_units {
        ([64.0, 160.0], "FE")
    } else {
        ([0.0, 160.0], "AE")
    };
    button_icon(batch, atlas, origin, UNIT, icon);
}

fn button_label(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    [x, y, w, h]: [f32; 4],
    label: &str,
) {
    button_frame(batch, atlas, (ox, oy), [x, y, w, h]);
    let (x, y) = (ox + x, oy + y);
    let width = HudBatch::text_width(atlas, label);
    batch.text(
        atlas,
        label,
        x + (w - width) / 2.0,
        y + (h - 8.0) / 2.0,
        INK,
        false,
    );
}

pub(super) fn button_icon(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    rect @ [x, y, w, h]: [f32; 4],
    ([sx, sy], fallback): ([f32; 2], &str),
) {
    if !atlas.sprites.contains_key("ae2:guis/states") {
        button_label(batch, atlas, (ox, oy), rect, fallback);
        return;
    }
    button_frame(batch, atlas, (ox, oy), rect);
    draw_texture(
        batch,
        atlas,
        "ae2:guis/states",
        (ox + x + (w - 16.0) / 2.0, oy + y + (h - 16.0) / 2.0),
        [sx, sy, 16.0, 16.0],
    );
}

fn button_frame(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    (ox, oy): (f32, f32),
    [x, y, w, h]: [f32; 4],
) {
    let (x, y) = (ox + x, oy + y);
    batch.fill(atlas, x, y, w, h, 0xff555555);
    batch.fill(atlas, x + 1.0, y + 1.0, w - 2.0, h - 2.0, 0xffdddddd);
}

pub(super) fn draw_texture(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    sprite: &str,
    (x, y): (f32, f32),
    [sx, sy, w, h]: [f32; 4],
) -> bool {
    let Some(mut rect) = atlas.sprites.get(sprite).copied() else {
        return false;
    };
    let du = (rect.u1 - rect.u0) / rect.w as f32;
    let dv = (rect.v1 - rect.v0) / rect.h as f32;
    rect.u0 += sx * du;
    rect.v0 += sy * dv;
    rect.u1 = rect.u0 + w * du;
    rect.v1 = rect.v0 + h * dv;
    batch.rect_uv(x, y, w, h, rect, u32::MAX);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ae2_spatial_anchor_syncs_all_counters_and_sends_overlay_rotation() {
        let mut state = State::open(Kind::SpatialAnchor, &[]).unwrap();
        let mut fields = Writer::new();
        fields.i16(0);
        fields.i64(4_294_967_400);
        for (field, value) in [(1, 17), (10, 2), (11, 32), (20, 3), (21, 47)] {
            fields.i16(field);
            fields.i32(value);
        }
        fields.i16(2);
        fields.i16(0); // YesNo.YES.
        fields.varint(-1);
        assert!(
            state
                .apply_payload(19, GUI_SYNC, &framed(19, fields))
                .unwrap()
        );
        let status = state.status();
        assert_eq!(status["power"], 4_294_967_400_i64);
        assert_eq!(status["loaded_chunks"], 17);
        assert_eq!(status["network_loaded_worlds"], 2);
        assert_eq!(status["network_loaded_chunks"], 32);
        assert_eq!(status["network_worlds"], 3);
        assert_eq!(status["network_chunks"], 47);
        assert_eq!(status["overlay"], true);
        let Click::Send("ae2:config_button", payload) = state.click((-10.0, 31.0), 1, false, 19)
        else {
            panic!("expected overlay button packet");
        };
        let mut packet = Reader::new(&payload);
        assert_eq!(packet.string(40).unwrap(), "overlay_mode");
        assert!(packet.bool().unwrap());
        assert_eq!(packet.remaining(), 0);
        assert_eq!(state.status()["overlay"], true);
        assert!(matches!(
            state.click((-10.0, 12.0), 0, false, 19),
            Click::Consumed
        ));
        assert_eq!(state.status()["display_unit"], "FE");

        let mut invalid = Writer::new();
        invalid.i16(1);
        invalid.i32(6);
        invalid.i16(2);
        invalid.i16(2); // UNDECIDED is not in OVERLAY_MODE's allowed values.
        invalid.varint(-1);
        assert!(
            state
                .apply_payload(19, GUI_SYNC, &framed(19, invalid))
                .is_err()
        );
        assert_eq!(state.status()["loaded_chunks"], 17);
    }

    #[test]
    fn ae2_vibration_chamber_syncs_inherited_enums_burn_percentage_and_fractional_rate() {
        let mut state = State::open(Kind::VibrationChamber, &[]).unwrap();
        let mut fields = Writer::new();
        for (field, ordinal) in [(0, 0), (1, 0), (5, 1), (6, 0)] {
            fields.i16(field);
            fields.i16(ordinal);
        }
        fields.i16(2);
        fields.f64(3.125);
        fields.i16(3);
        fields.i32(67);
        fields.varint(-1);
        let packet = framed(39, fields);
        assert!(!state.apply_payload(38, GUI_SYNC, &packet).unwrap());
        assert_eq!(state.status()["burn_percent"], 0);
        assert!(state.apply_payload(39, GUI_SYNC, &packet).unwrap());
        assert_eq!(state.status()["fuel_ticks_per_tick"], 3.125);
        assert_eq!(state.status()["burn_percent"], 67);
        assert!(
            state
                .apply_payload(39, GUI_SYNC, &packet[..packet.len() - 1])
                .is_err()
        );
        assert_eq!(state.status()["burn_percent"], 67);
    }

    fn framed(window: i32, fields: Writer) -> Vec<u8> {
        let mut packet = Writer::new();
        packet.varint(window);
        packet.varint(fields.data.len() as i32);
        packet.bytes(&fields.data);
        packet.data
    }

    fn priority_extra(value: i32, side: Option<u8>) -> Vec<u8> {
        let mut packet = Writer::new();
        if let Some(side) = side {
            packet.string("appeng.menu.locator.PartLocator");
            packet.i64(0);
            packet.bool(true);
            packet.u8(side);
        } else {
            packet.string("appeng.menu.locator.BlockEntityLocator");
            packet.i64(0);
        }
        packet.bool(false);
        packet.varint(value);
        packet.data
    }

    #[test]
    fn machine_panels_place_slots_in_java_wire_order() {
        let drive = State::open(Kind::Drive, &[]).unwrap();
        let condenser = State::open(Kind::Condenser, &[]).unwrap();
        let spatial = State::open(Kind::SpatialIo, &[]).unwrap();
        assert_eq!(drive.slot_position(309), Some((89.0, 86.0)));
        assert_eq!(drive.slot_position(0), Some((8.0, 175.0)));
        assert_eq!(drive.slot_position(35), Some((152.0, 153.0)));
        assert_eq!(condenser.slot_position(301), Some((105.0, 52.0)));
        assert_eq!(condenser.slot_position(302), Some((101.0, 26.0)));
        assert_eq!(spatial.slot_position(301), Some((113.0, 48.0)));
        assert_eq!(spatial.slot_position(302), None);
    }

    #[test]
    fn me_chest_and_sky_chest_share_inventory_coordinates_without_sharing_controls() {
        let mut me = State::open(Kind::MeChest, &[]).unwrap();
        let mut sky = State::open(Kind::SkyChest, &[]).unwrap();
        assert_eq!(me.slot_position(300), Some((80.0, 37.0)));
        assert!(me.slot_position(301).is_none());
        assert_eq!(sky.slot_position(300), Some((8.0, 18.0)));
        assert_eq!(sky.slot_position(308), Some((152.0, 18.0)));
        assert_eq!(sky.slot_position(309), Some((8.0, 36.0)));
        assert_eq!(sky.slot_position(335), Some((152.0, 72.0)));
        assert!(sky.slot_position(336).is_none());
        assert_eq!(sky.slot_position(9), Some((8.0, 103.0)));
        assert!(matches!(
            sky.click((160.0, 5.0), 0, false, 41),
            Click::Ignored
        ));
        let Click::Send(SWITCH_GUI, packet) = me.click((160.0, 5.0), 0, false, 41) else {
            panic!("ME Chest priority control");
        };
        let mut reader = Reader::new(&packet);
        assert!(reader.bool().unwrap());
        assert_eq!(reader.string(32).unwrap(), PRIORITY_ID);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn wireless_access_point_applies_64_bit_sync_and_keeps_link_slots_server_owned() {
        let mut state = State::open(Kind::WirelessAccessPoint, &[]).unwrap();
        assert!(state.contains_extension((190.0, 45.0)));
        assert!(!state.contains_extension((205.0, 45.0)));
        assert_eq!(state.slot_position(300), Some((80.0, 47.0)));
        assert_eq!(state.slot_position(301), Some((179.0, 6.0)));
        assert_eq!(state.slot_position(302), Some((179.0, 64.0)));
        assert!(matches!(
            state.click((180.0, 10.0), 0, false, 18),
            Click::Ignored
        ));
        assert!(matches!(
            state.click((180.0, 68.0), 0, false, 18),
            Click::Ignored
        ));

        let mut fields = Writer::new();
        fields.i16(1);
        fields.i64(298);
        fields.i16(2);
        fields.i64(4_000_000_000);
        fields.varint(-1);
        let packet = framed(18, fields);
        assert!(!state.apply_payload(19, GUI_SYNC, &packet).unwrap());
        assert!(state.apply_payload(18, GUI_SYNC, &packet).unwrap());
        assert_eq!(
            state.status(),
            json!({"range_x10": 298, "drain_x100": 4_000_000_000_i64, "display_unit": "AE"})
        );

        let mut delta = Writer::new();
        delta.i16(1);
        delta.i64(409);
        delta.varint(-1);
        assert!(
            state
                .apply_payload(18, GUI_SYNC, &framed(18, delta))
                .unwrap()
        );
        assert_eq!(state.status()["drain_x100"], json!(4_000_000_000_i64));
        assert!(matches!(
            state.click((-14.0, 8.0), 0, false, 18),
            Click::Consumed
        ));
        assert_eq!(state.status()["display_unit"], "FE");
    }

    #[test]
    fn condenser_applies_full_width_gui_fields_and_rejects_partial_updates() {
        let mut state = State::open(Kind::Condenser, &[]).unwrap();
        let mut update = Writer::new();
        update.i16(0);
        update.i64(250_000);
        update.i16(1);
        update.i64(125_000);
        update.i16(2);
        update.i16(2);
        update.varint(-1);
        let data = framed(18, update);
        assert!(!state.apply_payload(17, GUI_SYNC, &data).unwrap());
        assert!(state.apply_payload(18, GUI_SYNC, &data).unwrap());
        let before = state.status();
        assert_eq!(
            before,
            json!({"required_energy": 250_000, "stored_power": 125_000, "output": "SINGULARITY"})
        );
        let mut malformed = Writer::new();
        malformed.i16(1);
        malformed.i64(1);
        malformed.i16(2);
        malformed.i16(7);
        malformed.varint(-1);
        assert!(
            state
                .apply_payload(18, GUI_SYNC, &framed(18, malformed))
                .is_err()
        );
        assert_eq!(state.status(), before);

        let Click::Send("ae2:config_button", bytes) = state.click((130.0, 54.0), 1, false, 18)
        else {
            panic!("right-click must request the previous server mode");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.string(64).unwrap(), "condenser_output");
        assert!(reader.bool().unwrap());
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn spatial_port_applies_centipower_and_dimension_deltas() {
        let mut state = State::open(Kind::SpatialIo, &[]).unwrap();
        let mut update = Writer::new();
        update.i16(3);
        update.i64(6400);
        update.i16(0);
        update.i64(50_000_000_000);
        update.i16(33);
        update.i32(32);
        update.i16(31);
        update.i32(16);
        update.i16(32);
        update.i32(8);
        update.varint(-1);
        assert!(
            state
                .apply_payload(21, GUI_SYNC, &framed(21, update))
                .unwrap()
        );
        assert_eq!(
            state.status()["stored_power_x100"],
            json!(50_000_000_000_i64)
        );
        assert_eq!(state.status()["efficiency_x100"], json!(6400));
        assert_eq!(state.status()["region"], json!([16, 8, 32]));
        assert_eq!(format_power(12000, true), "240 FE");
    }

    #[test]
    fn drive_switches_screen_and_priority_edits_signed_values_over_ae2_actions() {
        let mut drive = State::open(Kind::Drive, &[]).unwrap();
        let Click::Send(SWITCH_GUI, bytes) = drive.click((160.0, 5.0), 0, false, 22) else {
            panic!("drive needs its priority tab");
        };
        let mut reader = Reader::new(&bytes);
        assert!(reader.bool().unwrap());
        assert_eq!(reader.string(32).unwrap(), PRIORITY_ID);
        assert_eq!(reader.remaining(), 0);

        assert!(State::open(Kind::Priority, &priority_extra(-9, Some(7))).is_none());
        assert!(State::open(Kind::Priority, &priority_extra(-9, None)).is_some());
        let mut priority = State::open(Kind::Priority, &priority_extra(-9, Some(3))).unwrap();
        assert_eq!(priority.status()["priority"], json!(-9));
        assert!(priority.focused());
        assert!(matches!(
            priority.key(KeyCode::KeyA, true, 23),
            Click::Consumed
        ));
        let Click::Send("ae2:gui_action", bytes) = priority.input("-2147483648", 23) else {
            panic!("signed priority needs a GUI action");
        };
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.varint().unwrap(), 23);
        assert_eq!(reader.string(32).unwrap(), "setPriority");
        assert!(reader.bool().unwrap());
        assert_eq!(reader.string(32).unwrap(), "-2147483648");
        assert_eq!(reader.remaining(), 0);
        assert!(matches!(
            priority.click((21.0, 74.0), 0, false, 23),
            Click::Consumed
        ));
        assert_eq!(priority.status()["priority"], json!(i32::MIN));
        assert!(
            matches!(priority.key(KeyCode::Enter, false, 23), Click::Send(SWITCH_GUI, p) if p == [0])
        );
    }
}
