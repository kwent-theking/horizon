//! Spatial Anchor and Vibration Chamber readouts for AE2 19.2.18.

use super::ae2::Click;
use super::ae2_machines::{
    INK, UNIT, button_icon, config_button, contains, draw_texture, format_power, power_button,
    recessed_panel, slot_frame, sync_field,
};
use horizon_client::hud::{HudAtlas, HudBatch};
use horizon_client::items::ItemStack;
use horizon_client::text::{Text, format_translation};
use horizon_protocol::{Error, Result, buf::Reader};
use serde_json::{Value, json};

#[derive(Clone, Copy, Default)]
pub(super) struct SpatialAnchor {
    power: i64,
    loaded_chunks: i32,
    overlay: bool,
    network_loaded_worlds: i32,
    network_loaded_chunks: i32,
    network_worlds: i32,
    network_chunks: i32,
    forge_units: bool,
}

impl SpatialAnchor {
    pub(super) const OVERLAY: [f32; 4] = [-18.0, 28.0, 16.0, 16.0];

    pub(super) fn apply_sync(&mut self, fields: &mut Reader<'_>) -> Result<()> {
        let mut next = *self;
        while let Some(field) = sync_field(fields)? {
            match field {
                0 => next.power = fields.i64()?,
                1 => next.loaded_chunks = fields.i32()?,
                2 => {
                    next.overlay = match fields.i16()? {
                        0 => true,
                        1 => false,
                        _ => return Err(Error::new("invalid AE2 spatial anchor overlay mode")),
                    };
                }
                10 => next.network_loaded_worlds = fields.i32()?,
                11 => next.network_loaded_chunks = fields.i32()?,
                20 => next.network_worlds = fields.i32()?,
                21 => next.network_chunks = fields.i32()?,
                _ => {
                    return Err(Error::new(format!(
                        "unknown AE2 spatial anchor field {field}"
                    )));
                }
            }
        }
        *self = next;
        Ok(())
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "power": self.power,
            "loaded_chunks": self.loaded_chunks,
            "overlay": self.overlay,
            "network_loaded_worlds": self.network_loaded_worlds,
            "network_loaded_chunks": self.network_loaded_chunks,
            "network_worlds": self.network_worlds,
            "network_chunks": self.network_chunks,
            "display_unit": if self.forge_units { "FE" } else { "AE" }
        })
    }

    pub(super) fn contains_extension(&self, point: (f32, f32)) -> bool {
        contains(UNIT, point) || contains(Self::OVERLAY, point)
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if button > 1 {
            return Click::Ignored;
        }
        if contains(UNIT, point) {
            self.forge_units = !self.forge_units;
            Click::Consumed
        } else if contains(Self::OVERLAY, point) {
            config_button("overlay_mode", button == 1)
        } else {
            Click::Ignored
        }
    }

    pub(super) fn draw(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin @ (ox, oy): (f32, f32),
        translate: &impl Fn(&str, &str) -> String,
    ) {
        let power = format!(
            "{}/t",
            format_power(self.power.saturating_mul(100), self.forge_units)
        );
        let used = format_translation(
            &translate("gui.ae2.SpatialAnchorUsedPower", "Energy Usage: %s"),
            &[Text::literal(power)],
        );
        let chunks = format_translation(
            &translate("gui.ae2.SpatialAnchorLoadedChunks", "Chunks loaded: %s"),
            &[Text::literal(self.loaded_chunks.to_string())],
        );
        let network_line = |key, fallback, counts: [i32; 2]| {
            let template = translate(key, fallback);
            // AE2 translations use Java's decimal placeholders for these counters.
            let template = template.replace("%d", "%s").replace("$d", "$s");
            format_translation(
                &template,
                &counts.map(|count| Text::literal(count.to_string())),
            )
            .plain()
        };
        for (x, y, text) in [
            (13.0, 21.0, used.plain()),
            (13.0, 31.0, chunks.plain()),
            (
                8.0,
                56.0,
                translate("gui.ae2.SpatialAnchorStatistics", "Network Statistics"),
            ),
            (
                13.0,
                71.0,
                network_line(
                    "gui.ae2.SpatialAnchorAllLoaded",
                    "Loading: %d chunks in %d worlds",
                    [self.network_loaded_chunks, self.network_loaded_worlds],
                ),
            ),
            (
                13.0,
                81.0,
                network_line(
                    "gui.ae2.SpatialAnchorAll",
                    "Spanning: %d chunks in %d worlds",
                    [self.network_chunks, self.network_worlds],
                ),
            ),
        ] {
            let first = batch.vertices.len();
            batch.text(atlas, &text, ox + x, oy + y, INK, false);
            batch.clip_since(first, ox + x, oy + y, ox + 188.0, oy + y + 10.0);
        }
        power_button(batch, atlas, origin, self.forge_units);
        let icon = if self.overlay {
            ([64.0, 240.0], "On")
        } else {
            ([48.0, 240.0], "Off")
        };
        button_icon(batch, atlas, origin, Self::OVERLAY, icon);
    }
}

const UPGRADES: usize = 3;
const TOOLBOX_SLOTS: usize = 9;
const UPGRADES_PANEL: [f32; 4] = [174.0, 0.0, 28.0, 64.0];
const TOOLBOX_PANEL: [f32; 4] = [174.0, 78.0, 59.0, 66.0];
const GENERATION_TOOLTIP: [f32; 4] = [97.0, 34.0, 10.0, 22.0];
const VIBRATION_SPRITE: &str = "ae2:guis/vibchamber";
const FUEL: (f32, f32) = (80.0, 37.0);

#[derive(Clone, Copy, Default)]
pub(super) struct VibrationChamber {
    toolbox: bool,
    toolbox_slot: Option<usize>,
    fuel_ticks_per_tick: f64,
    burn_percent: i32,
    forge_units: bool,
}

impl VibrationChamber {
    pub(super) const OWN_SLOTS: usize = UPGRADES + 1;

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
        self.toolbox_count() + Self::OWN_SLOTS
    }

    pub(super) fn sync_contents_count(&mut self, count: usize) -> Option<usize> {
        match count.checked_sub(Self::OWN_SLOTS + 36)? {
            0 => self.toolbox = false,
            TOOLBOX_SLOTS => self.toolbox = true,
            _ => return None,
        }
        Some(self.slot_count())
    }

    pub(super) fn wire_slot(&self, index: usize) -> Option<usize> {
        // UpgradeableMenu registers toolbox, upgrades and the inventory before the chamber adds fuel.
        let player = self.toolbox_count() + UPGRADES;
        if index < player {
            Some(300 + index)
        } else if index < player + 36 {
            Some(index - player)
        } else if index == player + 36 {
            Some(300 + player)
        } else {
            None
        }
    }

    pub(super) fn slot_position(&self, index: usize) -> Option<(f32, f32)> {
        let toolbox = self.toolbox_count();
        if index < toolbox {
            Some((
                175.0 + (index % 3) as f32 * 18.0,
                84.0 + (index / 3) as f32 * 18.0,
            ))
        } else {
            match index - toolbox {
                row @ 0..UPGRADES => Some((175.0, 6.0 + row as f32 * 18.0)),
                UPGRADES => Some(FUEL),
                _ => None,
            }
        }
    }

    pub(super) fn apply_sync(&mut self, fields: &mut Reader<'_>) -> Result<()> {
        let mut next = *self;
        while let Some(field) = sync_field(fields)? {
            match field {
                0 | 1 | 5 | 6 => {
                    fields.i16()?;
                } // Inherited settings, with no controls on this screen.
                2 => {
                    let rate = fields.f64()?;
                    if !rate.is_finite() || rate < 0.0 {
                        return Err(Error::new("invalid AE2 vibration chamber generation rate"));
                    }
                    next.fuel_ticks_per_tick = rate;
                }
                3 => {
                    let burn_percent = fields.i32()?;
                    if !(0..=100).contains(&burn_percent) {
                        return Err(Error::new("invalid AE2 vibration chamber burn percentage"));
                    }
                    next.burn_percent = burn_percent;
                }
                _ => {
                    return Err(Error::new(format!(
                        "unknown AE2 vibration chamber field {field}"
                    )));
                }
            }
        }
        *self = next;
        Ok(())
    }

    pub(super) fn status(&self) -> Value {
        json!({
            "fuel_ticks_per_tick": self.fuel_ticks_per_tick,
            "burn_percent": self.burn_percent,
            "toolbox": self.toolbox,
            "display_unit": if self.forge_units { "FE" } else { "AE" }
        })
    }

    pub(super) fn contains_extension(&self, point: (f32, f32)) -> bool {
        contains(UNIT, point)
            || contains(UPGRADES_PANEL, point)
            || (self.toolbox && contains(TOOLBOX_PANEL, point))
    }

    pub(super) fn click(&mut self, point: (f32, f32), button: u8) -> Click {
        if button <= 1 && contains(UNIT, point) {
            self.forge_units = !self.forge_units;
            Click::Consumed
        } else {
            Click::Ignored
        }
    }

    fn installed_cards(&self, slots: &[Option<ItemStack>], id: &str) -> usize {
        slots
            .iter()
            .skip(self.toolbox_count())
            .take(UPGRADES)
            .filter_map(Option::as_ref)
            .filter(|stack| &*stack.item == id)
            .count()
    }

    fn efficiency(&self, slots: &[Option<ItemStack>]) -> usize {
        100 + self.installed_cards(slots, "ae2:energy_card") * 50
    }

    fn generation(&self, slots: &[Option<ItemStack>]) -> (f64, f64) {
        // The common config values are not sent with the menu. Use the AE2 defaults.
        let fuel_energy = 5.0 * self.efficiency(slots) as f64 / 100.0;
        let maximum = 40.0 * (1.0 + 0.5 * self.installed_cards(slots, "ae2:speed_card") as f64);
        (
            self.fuel_ticks_per_tick * fuel_energy,
            maximum / fuel_energy,
        )
    }

    pub(super) fn generation_tooltip(
        &self,
        point: (f32, f32),
        slots: &[Option<ItemStack>],
    ) -> Option<[String; 2]> {
        contains(GENERATION_TOOLTIP, point).then(|| {
            let (power, _) = self.generation(slots);
            [
                format!(
                    "{}/t",
                    format_power((power * 100.0).round() as i64, self.forge_units)
                ),
                format!("Eff: {}.0%", self.efficiency(slots)),
            ]
        })
    }

    pub(super) fn draw_panels(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        origin @ (ox, oy): (f32, f32),
    ) {
        let panel = |batch: &mut HudBatch, [x, y, w, h]: [f32; 4]| {
            recessed_panel(batch, atlas, [ox + x, oy + y, w, h], 0xffc6c6c6);
        };
        panel(batch, UPGRADES_PANEL);
        if self.toolbox {
            let [x, y, w, h] = TOOLBOX_PANEL;
            if !draw_texture(
                batch,
                atlas,
                "ae2:guis/extra_panels",
                (ox + x, oy + y),
                [69.0, 62.0, w, h],
            ) {
                panel(batch, TOOLBOX_PANEL);
            }
        }
        for index in 0..self.slot_count() - 1 {
            if let Some((x, y)) = self.slot_position(index) {
                slot_frame(batch, atlas, ox + x, oy + y);
            }
        }
        power_button(batch, atlas, origin, self.forge_units);
    }

    pub(super) fn draw_fuel(
        &self,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        (ox, oy): (f32, f32),
        slots: &[Option<ItemStack>],
    ) {
        if slots
            .get(self.slot_count() - 1)
            .is_some_and(Option::is_none)
        {
            draw_texture(
                batch,
                atlas,
                "ae2:guis/states",
                (ox + FUEL.0, oy + FUEL.1),
                [240.0, 192.0, 16.0, 16.0],
            );
        }
        let (_, max_rate) = self.generation(slots);
        let rate = (self.fuel_ticks_per_tick * 100.0) as i64;
        let max_rate = (max_rate * 100.0) as i64;
        let generation_fill = 18 * rate.clamp(0, max_rate) / max_rate.max(1);
        for (x, y, width, height, source_y, fill, color) in [
            (
                80.0,
                20.0,
                14.0,
                13.0,
                0.0,
                (13 * self.burn_percent / 100) as f32,
                0xffef9a34,
            ),
            (
                99.0,
                36.0,
                6.0,
                18.0,
                14.0,
                generation_fill as f32,
                0xff6dadf3,
            ),
        ] {
            let offset = height - fill;
            if fill > 0.0
                && !draw_texture(
                    batch,
                    atlas,
                    VIBRATION_SPRITE,
                    (ox + x, oy + y + offset),
                    [176.0, source_y + offset, width, fill],
                )
            {
                batch.fill(atlas, ox + x, oy + y + offset, width, fill, color);
            }
        }
    }
}
