mod builtin;
mod color;
mod theme;

pub use builtin::builtin_themes;
pub use color::{Rgb, contrast_ratio};
pub use theme::{
    Appearance, ContrastCheck, Palette, Theme, ThemeError, ThemeFormat, ValidationReport,
};

