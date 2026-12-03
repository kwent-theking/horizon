//! Fixed-slot processing machines from AE2 19.2.18.

use super::ae2::Click;
use super::ae2_machines::{
    button_icon, config_button, contains, draw_texture, recessed_panel, slot_frame, sync_field,
};
use horizon_client::{
    hud::{HudAtlas, HudBatch},
    items::ItemStack,
    widgets::{Kind as WidgetKind, Node},
};
use horizon_protocol::{
    Error, Result,
    buf::{Reader, Writer},
};
use serde_json::{Value, json};

const TOOLBOX_SLOTS: usize = 9;
const REDSTONE_CARD: &str = "ae2:redstone_card";
const STORAGE_CELL_ICON: [f32; 2] = [240.0, 0.0];
type Rect = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Inscriber,
    MolecularAssembler,
    IoPort,
}

impl Kind {
    pub(super) fn assets(self) -> (&'static str, &'static str, &'static str, f32) {
        match self {
            Self::Inscriber => (
                "ae2:guis/inscriber",
                "gui.ae2.Inscriber",
                "Inscriber",
                178.0,
            ),
            Self::MolecularAssembler => (
                "ae2:guis/molecular_assembler",
                "gui.ae2.MolecularAssembler",
                "Molecular Assembler",
                199.0,
            ),
            Self::IoPort => ("ae2:guis/io_port", "gui.ae2.IOPort", "ME IO Port", 168.0),
        }
    }

    fn upgrades(self) -> usize {
        match self {
            Self::Inscriber => 4,
            Self::MolecularAssembler => 5,
            Self::IoPort => 3,
        }
    }

    pub(super) fn own_slots(self) -> usize {
        self.upgrades()
            + match self {
                Self::Inscriber => 4,
                Self::MolecularAssembler => 11,
                Self::IoPort => 12,
            }
    }

    fn machine_position(self, index: usize) -> Option<(f32, f32)> {
        match self {
            Self::Inscriber => [(39.0, 23.0), (39.0, 55.0), (63.0, 39.0), (113.0, 40.0)]
                .get(index)
                .copied(),
            Self::MolecularAssembler => match index {
                0..=8 => Some(grid(index, 3, 29.0, 31.0)),
                9 => Some((126.0, 16.0)),
                10 => Some((126.0, 49.0)),
                _ => None,
            },
            Self::IoPort => match index {
                0..=5 => Some(grid(index, 2, 19.0, 17.0)),
                6..=11 => Some(grid(index - 6, 2, 122.0, 17.0)),
                _ => None,
            },
        }
    }
}

fn grid(index: usize, columns: usize, x: f32, y: f32) -> (f32, f32) {
    (
        x + (index % columns) as f32 * 18.0,
        y + (index / columns) as f32 * 18.0,
    )
}

#[derive(Clone, Copy)]
struct Setting {
    name: &'static str,
    label: (&'static str, &'static str),
    value: &'static str,
    rect: Rect,
    icon: ([f32; 2], &'static str),
}

#[derive(Clone, Copy)]
pub(super) struct Processing {
    kind: Kind,
    toolbox: bool,
    toolbox_slot: Option<usize>,
    current: i32,
    maximum: i32,
    separate_sides: bool,
    auto_export: bool,
    input_capacity: usize,
    fullness: usize,
    operation: usize,
    redstone: usize,
}

impl Processing {
    pub(super) fn new(kind: Kind) -> Self {
        let (current, maximum) = match kind {
            Kind::Inscriber => (-1, -1),
            Kind::MolecularAssembler => (0, 100),
            Kind::IoPort => (0, 0),
        };
        Self {
            kind,
            toolbox: false,
            toolbox_slot: None,
            current,
            maximum,
            separate_sides: false,
            auto_export: false,
            input_capacity: 2,
            fullness: 0,
            operation: 1,
            redstone: 0,
        }
    }

    pub(super) fn initialize_toolbox(&mut self, slot: Option<usize>) {
        self.toolbox = slot.is_some();
        self.toolbox_slot = slot;
    }

    pub(super) fn set_toolbox_slot(&mut self, slot: Option<usize>) {
        self.toolbox_slot = slot;
    }

    pub(super) fn slot_locked(&self, slot: usize) -> bool {
        self.toolbox && self.toolbox_slot == Some(if slot == 504 { 40 } else { slot })
    }

    fn toolbox_count(&self) -> usize {
        if self.toolbox { TOOLBOX_SLOTS } else { 0 }
    }

    pub(super) fn slot_count(&self) -> usize {
        self.toolbox_count() + self.kind.own_slots()
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match count.checked_sub(self.kind.own_slots() + 36)? {
            0 => self.toolbox = false,
            TOOLBOX_SLOTS => self.toolbox = true,
            _ => return None,
        }
        Some(self.slot_count())
    }

    pub(super) fn wire_slot(&self, wire: usize) -> Option<usize> {
        // Only Inscriber adds its machine slots after UpgradeableMenu has added the player.
        let player = if self.kind == Kind::Inscriber {
            self.machine_start()
        } else {
            self.slot_count()
        };
        if wire < player {
            Some(300 + wire)
        } else if wire < player + 36 {
            Some(wire - player)
        } else if wire < self.slot_count() + 36 {
            Some(300 + wire - 36)
        } else {
            None
        }
    }

    fn machine_start(&self) -> usize {
        self.toolbox_count() + self.kind.upgrades()
    }

    pub(super) fn slot_position(&self, index: usize) -> Option<(f32, f32)> {
        let toolbox = self.toolbox_count();
        if index < toolbox {
            Some(grid(index, 3, 175.0, self.kind.assets().3 - 84.0))
        } else if index < self.machine_start() {
            Some((175.0, 6.0 + (index - toolbox) as f32 * 18.0))
        } else {
            self.kind.machine_position(index - self.machine_start())
        }
    }

    pub(super) fn slot_active(&self, local: usize, slots: &[Option<ItemStack>]) -> bool {
        let grid = 300 + self.machine_start();
        if self.kind != Kind::MolecularAssembler || !(grid..grid + 9).contains(&local) {
            return true;
        }
        // Occupied slots remain reachable when the pattern is removed. The server
        // validates individual ingredients against the installed pattern's recipe.
        slots.get(local - 300).is_some_and(Option::is_some)
            || slots
                .get(self.machine_start() + 9)
                .is_some_and(Option::is_some)
    }

    pub(super) fn apply_sync(&mut self, fields: &mut Reader<'_>) -> Result<()> {
        let mut next = *self;
        while let Some(field) = sync_field(fields)? {
            match (self.kind, field) {
                (_, 0) => next.redstone = enum_index(fields, 4, "redstone mode")?,
                (_, 1) => {
                    enum_index(fields, 5, "fuzzy mode")?;
                }
                (_, 5) => {
                    enum_index(fields, 3, "crafting mode")?;
                }
                (_, 6) => {
                    enum_index(fields, 3, "scheduling mode")?;
                }
                (Kind::Inscriber, 2) => next.maximum = fields.i32()?,
                (Kind::Inscriber, 3) | (Kind::MolecularAssembler, 4) => {
                    next.current = fields.i32()?;
                }
                (Kind::Inscriber, 7) => {
                    next.separate_sides = enum_index(fields, 2, "automation access mode")? == 0;
                }
                (Kind::Inscriber, 8) => {
                    next.auto_export = enum_index(fields, 2, "auto-export mode")? == 0;
                }
                (Kind::Inscriber, 9) => next.input_capacity = enum_index(fields, 3, "capacity")?,
                (Kind::IoPort, 2) => next.fullness = enum_index(fields, 3, "fullness mode")?,
                (Kind::IoPort, 3) => next.operation = enum_index(fields, 2, "operation mode")?,
                _ => return Err(Error::new(format!("unknown AE2 processing field {field}"))),
            }
        }
        *self = next;
        Ok(())
    }

    fn progress(&self, scale: i32) -> i32 {
        if self.maximum <= 0 {
            return 0;
        }
        let current = i64::from(self.current.clamp(0, self.maximum));
        (current * i64::from(scale) / i64::from(self.maximum)) as i32
    }

    pub(super) fn status(&self) -> Value {
        let mut status = match self.kind {
            Kind::Inscriber => json!({
                "processing_time": self.current,
                "max_processing_time": self.maximum,
                "progress_percent": self.progress(100),
                "separate_sides": self.separate_sides,
                "auto_export": self.auto_export,
                "input_capacity": ([1, 4, 64][self.input_capacity]),
            }),
            Kind::MolecularAssembler => json!({
                "progress_percent": self.progress(100),
            }),
            Kind::IoPort => json!({
                "fullness_mode": (["EMPTY", "HALF", "FULL"][self.fullness]),
                "operation_mode": (["FILL", "EMPTY"][self.operation]),
                "redstone_mode": (["IGNORE", "LOW_SIGNAL", "HIGH_SIGNAL", "SIGNAL_PULSE"][self.redstone]),
            }),
        };
        status["toolbox"] = json!(self.toolbox);
        status
    }

    fn has_redstone_card(&self, slots: &[Option<ItemStack>]) -> bool {
        (self.toolbox_count()..self.machine_start()).any(|index| {
            slots
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|stack| &*stack.item == REDSTONE_CARD)
        })
    }

    fn settings(&self, slots: &[Option<ItemStack>]) -> impl Iterator<Item = Setting> {
        // The settings occupy the left toolbar. Horizon uses its own help UI.
        const FIRST: Rect = [-18.0, 6.0, 16.0, 16.0];
        const SECOND: Rect = [-18.0, 28.0, 16.0, 16.0];
        const THIRD: Rect = [-18.0, 50.0, 16.0, 16.0];
        let settings = match self.kind {
            Kind::Inscriber => [
                Some(Setting {
                    name: "inscriber_separate_sides",
                    label: (
                        "gui.tooltips.ae2.InscriberSideness",
                        "Automation Access Mode",
                    ),
                    value: if self.separate_sides {
                        "Separate sides"
                    } else {
                        "Combined sides"
                    },
                    rect: FIRST,
                    icon: (
                        if self.separate_sides {
                            [80.0, 96.0]
                        } else {
                            [96.0, 96.0]
                        },
                        "S",
                    ),
                }),
                Some(Setting {
                    name: "auto_export",
                    label: ("gui.tooltips.ae2.AutoExport", "Auto-Export"),
                    value: if self.auto_export { "On" } else { "Off" },
                    rect: SECOND,
                    icon: (
                        if self.auto_export {
                            [128.0, 96.0]
                        } else {
                            [112.0, 96.0]
                        },
                        if self.auto_export { "On" } else { "Off" },
                    ),
                }),
                Some(Setting {
                    name: "inscriber_input_capacity",
                    label: (
                        "gui.tooltips.ae2.InscriberBufferSize",
                        "Input Slot Stack Size",
                    ),
                    value: ["1", "4", "64"][self.input_capacity],
                    rect: THIRD,
                    icon: (
                        [[176.0, 96.0], [144.0, 96.0], [160.0, 96.0]][self.input_capacity],
                        ["1", "4", "64"][self.input_capacity],
                    ),
                }),
            ],
            Kind::MolecularAssembler => [None; 3],
            Kind::IoPort => [
                Some(Setting {
                    name: "fullness_mode",
                    label: ("gui.tooltips.ae2.OperationMode", "Move Cells When"),
                    value: ["When empty", "When work is done", "When full"][self.fullness],
                    rect: FIRST,
                    icon: (
                        [self.fullness as f32 * 16.0, 80.0],
                        ["E", "½", "F"][self.fullness],
                    ),
                }),
                self.has_redstone_card(slots).then_some(Setting {
                    name: "redstone_controlled",
                    label: ("gui.tooltips.ae2.RedstoneMode", "Redstone Mode"),
                    value: ["Ignore", "Low signal", "High signal", "Signal pulse"][self.redstone],
                    rect: SECOND,
                    icon: (
                        [[48.0, 0.0], [0.0, 0.0], [16.0, 0.0], [32.0, 0.0]][self.redstone],
                        "R",
                    ),
                }),
                Some(Setting {
                    name: "operation_mode",
                    label: ("gui.tooltips.ae2.TransferDirection", "Transfer Direction"),
                    value: ["Fill cells", "Empty cells"][self.operation],
                    rect: [80.0, 17.0, 16.0, 16.0],
                    icon: (
                        [[48.0, 48.0], [32.0, 48.0]][self.operation],
                        ["<", ">"][self.operation],
                    ),
                }),
            ],
        };
        settings.into_iter().flatten()
    }

    fn progress_rect(&self) -> Option<Rect> {
        match self.kind {
            Kind::Inscriber => Some([135.0, 39.0, 6.0, 18.0]),
            Kind::MolecularAssembler => Some([148.0, 48.0, 6.0, 18.0]),
            Kind::IoPort => None,
        }
    }

    fn upgrades_panel(&self) -> Rect {
        [174.0, 0.0, 28.0, 10.0 + self.kind.upgrades() as f32 * 18.0]
    }

    fn toolbox_panel(&self) -> Rect {
        [174.0, self.kind.assets().3 - 90.0, 59.0, 66.0]
    }

    pub(super) fn contains_extension(
        &self,
        point: (f32, f32),
        slots: &[Option<ItemStack>],
    ) -> bool {
        contains(self.upgrades_panel(), point)
            || (self.toolbox && contains(self.toolbox_panel(), point))
            || self
                .settings(slots)
                .any(|setting| contains(setting.rect, point))
    }

    pub(super) fn click(
        &self,
        point: (f32, f32),
        button: u8,
        slots: &[Option<ItemStack>],
    ) -> Click {
        if button <= 1
            && let Some(setting) = self
                .settings(slots)
                .find(|setting| contains(setting.rect, point))
        {
            config_button(setting.name, button == 1)
        } else {
            Click::Ignored
        }
    }

    pub(super) fn nodes(
        &self,
        (ox, oy): (f32, f32),
        slots: &[Option<ItemStack>],
        translate: impl Fn(&str, &str) -> String,
    ) -> Vec<Node> {
        self.settings(slots)
            .map(|setting| {
                let [x, y, w, h] = setting.rect;
                Node {
                    id: format!("ae2-{}", setting.name.replace('_', "-")),
                    kind: WidgetKind::Button,
                    label: Some(translate(setting.label.0, setting.label.1)),
                    rect: [ox + x, oy + y, w, h],
                    enabled: true,
                }
            })
            .collect()
    }

    pub(super) fn tooltip(
        &self,
        point: (f32, f32),
        slots: &[Option<ItemStack>],
        translate: impl Fn(&str, &str) -> String,
    ) -> Option<String> {
        if let Some(setting) = self
            .settings(slots)
            .find(|setting| contains(setting.rect, point))
        {
            return Some(format!(
                "{} ({})",
                translate(setting.label.0, setting.label.1),
                setting.value,
            ));
        }
        if let Some([x, y, w, h]) = self.progress_rect()
            && contains([x - 2.0, y - 2.0, w + 4.0, h + 4.0], point)
        {
            return Some(format!("{}%", self.progress(100)));
        }
        if self.kind == Kind::Inscriber {
            for index in 0..4 {
                let (x, y) = self.kind.machine_position(index)?;
                if contains([x, y, 16.0, 16.0], point)
                    && slots
                        .get(self.machine_start() + index)
                        .is_some_and(Option::is_none)
                {
                    let role = if index == 3 { "Output" } else { "Input" };
                    let sides = if self.separate_sides {
                        [
                            "top",
                            "bottom",
                            "left, right, front, back",
                            "left, right, front, back",
                        ][index]
                    } else {
                        "any side"
                    };
                    return Some(format!("{role} ({sides})"));
                }
            }
        }
        None
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin @ (ox, oy): (f32, f32),
        slots: &[Option<ItemStack>],
    ) {
        let panels = [
            Some(self.upgrades_panel()),
            self.toolbox.then(|| self.toolbox_panel()),
        ];
        for [x, y, w, h] in panels.into_iter().flatten() {
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffc6c6c6);
        }
        for index in 0..self.machine_start() {
            if let Some((x, y)) = self.slot_position(index) {
                slot_frame(batch, atlas, ox + x, oy + y);
            }
        }
        for setting in self.settings(slots) {
            button_icon(batch, atlas, origin, setting.rect, setting.icon);
        }
        if let Some([x, y, w, h]) = self.progress_rect() {
            let fill = self.progress(h as i32) as f32;
            batch.fill(atlas, ox + x, oy + y, w, h, 0xff585858);
            if fill > 0.0
                && !draw_texture(
                    batch,
                    atlas,
                    self.kind.assets().0,
                    (ox + x, oy + y + h - fill),
                    [176.0, h - fill, w, fill],
                )
            {
                batch.fill(atlas, ox + x, oy + y + h - fill, w, fill, 0xff6dadf3);
            }
        }
        let machine = self.machine_start();
        for index in 0..self.kind.own_slots() - self.kind.upgrades() {
            let Some((x, y)) = self.kind.machine_position(index) else {
                continue;
            };
            let empty = slots.get(machine + index).is_none_or(Option::is_none);
            let icon = match self.kind {
                Kind::Inscriber => [[224.0, 32.0], [224.0, 32.0], [224.0, 48.0]]
                    .get(index)
                    .copied(),
                Kind::MolecularAssembler if index < 9 => {
                    slot_frame(batch, atlas, ox + x, oy + y);
                    if !self.slot_active(300 + machine + index, slots) {
                        batch.fill(atlas, ox + x - 1.0, oy + y - 1.0, 18.0, 18.0, 0xaac6c6c6);
                    }
                    None
                }
                Kind::MolecularAssembler if index == 9 => Some([240.0, 128.0]),
                Kind::MolecularAssembler => None,
                Kind::IoPort => Some(STORAGE_CELL_ICON),
            };
            if empty && let Some([sx, sy]) = icon {
                draw_texture(
                    batch,
                    atlas,
                    "ae2:guis/states",
                    (ox + x, oy + y),
                    [sx, sy, 16.0, 16.0],
                );
            }
        }
    }

    pub(super) fn pictograms(&self) -> &'static [(&'static str, f32, f32)] {
        match self.kind {
            Kind::IoPort => &[
                ("ae2:item_storage_cell_1k", 58.0, 17.0),
                ("ae2:drive", 102.0, 17.0),
            ],
            _ => &[],
        }
    }
}

pub(super) fn move_region(slot: usize) -> Click {
    let mut packet = Writer::new();
    packet.varint(14); // InventoryAction.MOVE_REGION
    packet.i32(slot as i32);
    packet.i64(0);
    packet.varint(0); // Empty optional item stack.
    Click::Send("ae2:inventory_action", packet.data)
}

fn enum_index(reader: &mut Reader<'_>, count: usize, name: &str) -> Result<usize> {
    usize::try_from(reader.i16()?)
        .ok()
        .filter(|&index| index < count)
        .ok_or_else(|| Error::new(format!("invalid AE2 {name}")))
}
