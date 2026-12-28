use crate::color::Rgb;
use crate::theme::{Appearance, Palette, SCHEMA_VERSION, Theme};

const fn color(value: u32) -> Rgb {
    Rgb::from_hex(value)
}

pub fn builtin_themes() -> Vec<Theme> {
    vec![dawn(), night(), vinyl()]
}

pub fn dawn() -> Theme {
    Theme {
        schema_version: SCHEMA_VERSION,
        id: "soniq.dawn".into(),
        name: "Рассвет".into(),
        author: Some("soniq".into()),
        appearance: Appearance::Light,
        colors: Palette {
            canvas: color(0xf7f5ef),
            sunken: color(0xeeeae0),
            raised: color(0xffffff),
            hover: color(0xe9e4d8),
            border_subtle: color(0xd8d2c4),
            border_control: color(0x6b716c),
            text_primary: color(0x13201e),
            text_secondary: color(0x44514e),
            text_muted: color(0x586460),
            accent_solid: color(0x0c6b62),
            accent_hover: color(0x085850),
            accent_on: color(0xffffff),
            accent_fg: color(0x076158),
            accent_subtle: color(0xddf1eb),
            focus_ring: color(0x0a5fcc),
            like_fg: color(0xb4235a),
            like_subtle: color(0xfce4eb),
            success_fg: color(0x126a43),
            success_subtle: color(0xe1f4e9),
            warning_fg: color(0x7a4a00),
            warning_subtle: color(0xfff0d1),
            danger_fg: color(0xb3261e),
            danger_subtle: color(0xfce7e3),
            danger_solid: color(0xb3261e),
            danger_on: color(0xffffff),
        },
    }
}

pub fn night() -> Theme {
    Theme {
        schema_version: SCHEMA_VERSION,
        id: "soniq.night".into(),
        name: "Ночная смена".into(),
        author: Some("soniq".into()),
        appearance: Appearance::Dark,
        colors: Palette {
            canvas: color(0x0e1418),
            sunken: color(0x090e12),
            raised: color(0x182129),
            hover: color(0x24323d),
            border_subtle: color(0x2e3c48),
            border_control: color(0x7b91a2),
            text_primary: color(0xf2f6f7),
            text_secondary: color(0xbecbd3),
            text_muted: color(0x9aaebb),
            accent_solid: color(0x62e2c3),
            accent_hover: color(0x86ebd5),
            accent_on: color(0x052b25),
            accent_fg: color(0x6fe4c9),
            accent_subtle: color(0x123f3a),
            focus_ring: color(0x8ac8ff),
            like_fg: color(0xff8bb3),
            like_subtle: color(0x431e30),
            success_fg: color(0x6adba4),
            success_subtle: color(0x123a2b),
            warning_fg: color(0xffd166),
            warning_subtle: color(0x41351a),
            danger_fg: color(0xff8e8e),
            danger_subtle: color(0x442223),
            danger_solid: color(0xff8e8e),
            danger_on: color(0x351013),
        },
    }
}

pub fn vinyl() -> Theme {
    Theme {
        schema_version: SCHEMA_VERSION,
        id: "soniq.vinyl".into(),
        name: "Чёрный винил".into(),
        author: Some("soniq".into()),
        appearance: Appearance::Dark,
        colors: Palette {
            canvas: color(0x000000),
            sunken: color(0x000000),
            raised: color(0x0d1116),
            hover: color(0x181d24),
            border_subtle: color(0x242b34),
            border_control: color(0x7b8c9d),
            text_primary: color(0xf4f6f8),
            text_secondary: color(0xc2cad3),
            text_muted: color(0x9caab8),
            accent_solid: color(0xc2b2ff),
            accent_hover: color(0xd7ccff),
            accent_on: color(0x1a1238),
            accent_fg: color(0xc9b9ff),
            accent_subtle: color(0x251c46),
            focus_ring: color(0x8dcbff),
            like_fg: color(0xff8db6),
            like_subtle: color(0x3c1e2d),
            success_fg: color(0x74e3aa),
            success_subtle: color(0x113323),
            warning_fg: color(0xffd166),
            warning_subtle: color(0x3d3117),
            danger_fg: color(0xff9299),
            danger_subtle: color(0x401d24),
            danger_solid: color(0xff9299),
            danger_on: color(0x380f18),
        },
    }
}
