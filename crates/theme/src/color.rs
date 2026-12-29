use std::fmt;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn from_hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xff) as u8,
            g: ((value >> 8) & 0xff) as u8,
            b: (value & 0xff) as u8,
        }
    }

    pub fn parse_hex(value: &str) -> Option<Self> {
        let hex = value.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Self::from_hex)
    }

    pub const fn packed(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }

    fn channel_luminance(channel: u8) -> f64 {
        let channel = channel as f64 / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    pub fn relative_luminance(self) -> f64 {
        0.2126 * Self::channel_luminance(self.r)
            + 0.7152 * Self::channel_luminance(self.g)
            + 0.0722 * Self::channel_luminance(self.b)
    }
}

pub fn contrast_ratio(first: Rgb, second: Rgb) -> f64 {
    let first = first.relative_luminance();
    let second = second.relative_luminance();
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl Serialize for Rgb {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse_hex(&value)
            .ok_or_else(|| de::Error::custom(format!("invalid color {value:?}; expected #RRGGBB")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_six_digit_opaque_colors() {
        assert_eq!(Rgb::parse_hex("#0C6B62"), Some(Rgb::from_hex(0x0c6b62)));
        for invalid in ["0C6B62", "#0C6B6", "#0C6B622", "#GGGGGG", "#0c6b6z"] {
            assert_eq!(Rgb::parse_hex(invalid), None);
        }
    }

    #[test]
    fn contrast_extremes_are_known() {
        assert!((contrast_ratio(Rgb::from_hex(0), Rgb::from_hex(0xffffff)) - 21.0).abs() < 0.01);
        assert_eq!(
            contrast_ratio(Rgb::from_hex(0x123456), Rgb::from_hex(0x123456)),
            1.0
        );
    }
}
