//! Clientbound readings from the Homeostatic NeoForge server.

use horizon_world::nbt::{Limits, Tag, read_network};

pub const TEMPERATURE_CHANNEL: &str = "homeostatic:temperature_data";

const LIMITS: Limits = Limits {
    max_bytes: 2048,
    max_nodes: 32,
    max_depth: 4,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temperature {
    pub local: f32,
    pub skin: f32,
    pub last_skin: f32,
    pub core: f32,
}

impl Temperature {
    pub fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() > LIMITS.max_bytes {
            return None;
        }
        let (tag, used) = read_network(payload, LIMITS).ok()?;
        if used != payload.len() {
            return None;
        }
        let number = |key| {
            match tag.get(key) {
                Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
                _ => None,
            }
            .filter(|value| value.is_finite())
        };
        Some(Self {
            local: number("localTemperature")?,
            skin: number("skinTemperature")?,
            last_skin: number("lastSkinTemperature")?,
            core: number("coreTemperature")?,
        })
    }

    fn fahrenheit(value: f32) -> f64 {
        25.270_270_27 + 44.864_864_86 * f64::from(value)
    }

    pub fn celsius(value: f32) -> f64 {
        (Self::fahrenheit(value) - 32.0) * 0.5556
    }

    pub fn hud_text(self, fahrenheit: bool) -> String {
        if fahrenheit {
            format!("{:.0} °F", Self::fahrenheit(self.local))
        } else {
            format!("{:.0} °C", Self::celsius(self.local))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_world::nbt::{parse_snbt, write_network};

    #[test]
    fn homeostatic_temperature_decode_checks_the_exact_payload() {
        let (tag, _) = parse_snbt("{localTemperature:1.0f,skinTemperature:1.5f,lastSkinTemperature:1.4f,coreTemperature:1.6f}").unwrap();
        let mut bytes = write_network(&tag, LIMITS).unwrap();
        let sample = Temperature::decode(&bytes).unwrap();
        assert_eq!(sample.local, 1.0);
        assert_eq!(sample.hud_text(false), "21 °C");
        assert_eq!(sample.hud_text(true), "70 °F");
        assert!(Temperature::decode(&bytes[..bytes.len() - 1]).is_none());
        bytes.push(0);
        assert!(Temperature::decode(&bytes).is_none());
        assert!(Temperature::decode(&vec![0; 2049]).is_none());
    }
}
