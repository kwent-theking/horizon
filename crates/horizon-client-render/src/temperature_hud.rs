//! Position and scale shared by the temperature HUD and its layout preview.
use crate::{
    hud::{HudAtlas, HudBatch, rgba},
    options_file::{OptionsFile, V},
};

pub const MIN_PERCENT: i32 = 50;
pub const MAX_PERCENT: i32 = 200;
pub const CUSTOM_POSITION: i32 = 3;
const POSITION_KEYS: [&str; 2] = ["horizonTemperatureX", "horizonTemperatureY"];
const EDGE: f32 = 4.0;

pub fn percent(options: &OptionsFile) -> i32 {
    match options.int("horizonTemperatureScale") {
        0 => match options.int("horizonTemperatureSize") {
            0 => 75,
            2 => 150,
            _ => 100,
        },
        value => value.clamp(MIN_PERCENT, MAX_PERCENT),
    }
}

pub fn position(options: &OptionsFile) -> [f32; 2] {
    POSITION_KEYS.map(|key| options.double(key).clamp(0.0, 1.0) as f32)
}

pub fn set_position(options: &mut OptionsFile, position: [f32; 2]) {
    options.set("horizonTemperaturePosition", V::Int(CUSTOM_POSITION));
    for (key, value) in POSITION_KEYS.into_iter().zip(position) {
        options.set(key, V::Double(f64::from(value.clamp(0.0, 1.0))));
    }
}

pub struct Reading {
    pub width: f32,
    pub height: f32,
    pub padding: f32,
    scale: f32,
}

impl Reading {
    pub fn new(atlas: &HudAtlas, options: &OptionsFile, text: &str) -> Self {
        let scale = percent(options) as f32 / 100.0;
        let padding = if options.int("horizonTemperatureStyle") == 1 {
            3.0
        } else {
            0.0
        };
        Self {
            width: HudBatch::text_width(atlas, text) * scale,
            height: 9.0 * scale,
            padding,
            scale,
        }
    }

    pub fn custom_origin(&self, [width, height]: [f32; 2], ratios: [f32; 2]) -> (f32, f32) {
        let [x, y] = [width, height].map(|extent| extent.max(0.0));
        let edge = EDGE + self.padding;
        (
            edge + (x - self.width - 2.0 * edge).max(0.0) * ratios[0],
            edge + (y - self.height - 2.0 * edge).max(0.0) * ratios[1],
        )
    }

    pub fn draw(&self, batch: &mut HudBatch, atlas: &HudAtlas, text: &str, (x, y): (f32, f32)) {
        let pad = self.padding;
        if pad > 0.0 {
            batch.fill(
                atlas,
                x - pad,
                y - pad,
                self.width + 2.0 * pad,
                self.height + 2.0 * pad,
                rgba(18, 22, 26, 200),
            );
        }
        let start = batch.vertices.len();
        batch.text(atlas, text, x, y, u32::MAX, true);
        if self.scale != 1.0 {
            batch.scale_since(start, x, y, self.scale, self.scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_sizes_and_custom_layout_round_trip() {
        let mut options = OptionsFile::default();
        options.set("horizonTemperatureSize", V::Int(2));
        assert_eq!(percent(&options), 150);
        options.set("horizonTemperatureScale", V::Int(125));
        set_position(&mut options, [0.25, 1.5]);
        let loaded = OptionsFile::parse(&options.serialize());
        assert_eq!(loaded.int("horizonTemperaturePosition"), CUSTOM_POSITION);
        assert_eq!(percent(&loaded), 125);
        assert_eq!(position(&loaded), [0.25, 1.0]);
    }

    #[test]
    fn custom_layout_keeps_the_entire_badge_inside_the_screen() {
        let reading = Reading {
            width: 50.0,
            height: 18.0,
            padding: 3.0,
            scale: 2.0,
        };
        assert_eq!(
            reading.custom_origin([320.0, 180.0], [0.0, 0.0]),
            (7.0, 7.0)
        );
        assert_eq!(
            reading.custom_origin([320.0, 180.0], [1.0, 1.0]),
            (263.0, 155.0)
        );
    }
}
