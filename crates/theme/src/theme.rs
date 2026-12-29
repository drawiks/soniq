use serde::{Deserialize, Serialize};

use crate::color::{Rgb, contrast_ratio};

pub const SCHEMA_VERSION: u32 = 1;
const MAX_THEME_BYTES: usize = 64 * 1024;
const MIN_TEXT_CONTRAST: f64 = 4.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub canvas: Rgb,
    pub sunken: Rgb,
    pub raised: Rgb,
    pub hover: Rgb,
    pub border_subtle: Rgb,
    pub border_control: Rgb,
    pub text_primary: Rgb,
    pub text_secondary: Rgb,
    pub text_muted: Rgb,
    pub accent_solid: Rgb,
    pub accent_hover: Rgb,
    pub accent_on: Rgb,
    pub accent_fg: Rgb,
    pub accent_subtle: Rgb,
    pub focus_ring: Rgb,
    pub like_fg: Rgb,
    pub like_subtle: Rgb,
    pub success_fg: Rgb,
    pub success_subtle: Rgb,
    pub warning_fg: Rgb,
    pub warning_subtle: Rgb,
    pub danger_fg: Rgb,
    pub danger_subtle: Rgb,
    pub danger_solid: Rgb,
    pub danger_on: Rgb,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub appearance: Appearance,
    pub colors: Palette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeFormat {
    Toml,
    Json,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContrastCheck {
    pub label: &'static str,
    pub foreground: &'static str,
    pub background: &'static str,
    pub ratio: f64,
    pub minimum: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidationReport {
    pub checks: Vec<ContrastCheck>,
}

impl ValidationReport {
    pub fn passed(&self) -> bool {
        self.checks.iter().all(|check| check.passed)
    }

    pub fn failures(&self) -> impl Iterator<Item = &ContrastCheck> {
        self.checks.iter().filter(|check| !check.passed)
    }

    pub fn minimum_ratio(&self) -> f64 {
        self.checks
            .iter()
            .map(|check| check.ratio)
            .fold(f64::INFINITY, f64::min)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("theme file is too large")]
    TooLarge,
    #[error("unsupported theme schema version {0}")]
    UnsupportedVersion(u32),
    #[error("custom theme id must start with user.")]
    InvalidId,
    #[error("theme name must contain 1 to 64 characters")]
    InvalidName,
    #[error("theme author must contain at most 64 characters")]
    InvalidAuthor,
    #[error("theme does not meet contrast requirements: {0}")]
    Contrast(String),
    #[error("invalid theme TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("invalid theme JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("could not serialize theme: {0}")]
    SerializeToml(#[from] toml::ser::Error),
}

impl Theme {
    pub fn parse(input: &str, format: ThemeFormat) -> Result<Self, ThemeError> {
        if input.len() > MAX_THEME_BYTES {
            return Err(ThemeError::TooLarge);
        }
        match format {
            ThemeFormat::Toml => Ok(toml::from_str(input)?),
            ThemeFormat::Json => Ok(serde_json::from_str(input)?),
        }
    }

    pub fn validate_custom(&self) -> Result<ValidationReport, ThemeError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ThemeError::UnsupportedVersion(self.schema_version));
        }
        if !valid_custom_id(&self.id) {
            return Err(ThemeError::InvalidId);
        }
        let name_len = self.name.trim().chars().count();
        if name_len == 0 || name_len > 64 {
            return Err(ThemeError::InvalidName);
        }
        if self
            .author
            .as_ref()
            .is_some_and(|author| author.chars().count() > 64)
        {
            return Err(ThemeError::InvalidAuthor);
        }
        let report = self.contrast_report();
        if let Some(failure) = report.failures().next() {
            return Err(ThemeError::Contrast(format!(
                "{} on {} is {:.2}:1, need {:.1}:1",
                failure.label, failure.background, failure.ratio, failure.minimum
            )));
        }
        Ok(report)
    }

    pub fn contrast_report(&self) -> ValidationReport {
        let colors = &self.colors;
        let pairs = [
            ("text_primary", "canvas", colors.text_primary, colors.canvas),
            ("text_primary", "raised", colors.text_primary, colors.raised),
            (
                "text_secondary",
                "canvas",
                colors.text_secondary,
                colors.canvas,
            ),
            (
                "text_secondary",
                "raised",
                colors.text_secondary,
                colors.raised,
            ),
            ("text_muted", "canvas", colors.text_muted, colors.canvas),
            ("text_muted", "raised", colors.text_muted, colors.raised),
            (
                "accent_on",
                "accent_solid",
                colors.accent_on,
                colors.accent_solid,
            ),
            (
                "accent_fg",
                "accent_subtle",
                colors.accent_fg,
                colors.accent_subtle,
            ),
            ("focus_ring", "canvas", colors.focus_ring, colors.canvas),
            ("focus_ring", "raised", colors.focus_ring, colors.raised),
            ("like_fg", "canvas", colors.like_fg, colors.canvas),
            ("like_fg", "like_subtle", colors.like_fg, colors.like_subtle),
            (
                "success_fg",
                "success_subtle",
                colors.success_fg,
                colors.success_subtle,
            ),
            (
                "warning_fg",
                "warning_subtle",
                colors.warning_fg,
                colors.warning_subtle,
            ),
            (
                "danger_fg",
                "danger_subtle",
                colors.danger_fg,
                colors.danger_subtle,
            ),
            ("danger_fg", "canvas", colors.danger_fg, colors.canvas),
            (
                "danger_on",
                "danger_solid",
                colors.danger_on,
                colors.danger_solid,
            ),
            (
                "border_control",
                "canvas",
                colors.border_control,
                colors.canvas,
            ),
            (
                "border_control",
                "raised",
                colors.border_control,
                colors.raised,
            ),
        ];
        ValidationReport {
            checks: pairs
                .into_iter()
                .map(|(label, background, foreground, backdrop)| {
                    let ratio = contrast_ratio(foreground, backdrop);
                    ContrastCheck {
                        label,
                        foreground: label,
                        background,
                        ratio,
                        minimum: MIN_TEXT_CONTRAST,
                        passed: ratio >= MIN_TEXT_CONTRAST,
                    }
                })
                .collect(),
        }
    }

    pub fn to_toml(&self) -> Result<String, ThemeError> {
        Ok(toml::to_string_pretty(self)?)
    }

    pub fn to_json(&self) -> Result<String, ThemeError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

fn valid_custom_id(id: &str) -> bool {
    let Some(suffix) = id.strip_prefix("user.") else {
        return false;
    };
    !suffix.is_empty()
        && id.len() <= 64
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::builtin_themes;

    #[test]
    fn built_in_themes_pass_contrast_checks() {
        for theme in builtin_themes() {
            let report = theme.contrast_report();
            assert!(
                report.passed(),
                "{} failed: {:?}",
                theme.id,
                report.failures().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn custom_theme_round_trips_through_toml_and_json() {
        let mut theme = builtin_themes().remove(0);
        theme.id = "user.mine".into();
        theme.author = Some("draw".into());
        let report = theme.validate_custom().unwrap();
        assert!(report.passed());
        let from_toml = Theme::parse(&theme.to_toml().unwrap(), ThemeFormat::Toml).unwrap();
        let from_json = Theme::parse(&theme.to_json().unwrap(), ThemeFormat::Json).unwrap();
        assert_eq!(from_toml, theme);
        assert_eq!(from_json, theme);
    }

    #[test]
    fn custom_theme_rejects_bad_ids_and_low_contrast() {
        let mut theme = builtin_themes().remove(0);
        assert!(matches!(
            theme.validate_custom(),
            Err(ThemeError::InvalidId)
        ));
        theme.id = "user.mine".into();
        theme.colors.text_primary = theme.colors.canvas;
        assert!(matches!(
            theme.validate_custom(),
            Err(ThemeError::Contrast(_))
        ));
    }

    #[test]
    fn parser_rejects_unknown_fields_and_alpha_colors() {
        let mut theme = builtin_themes().remove(0);
        theme.id = "user.mine".into();
        let text = theme.to_toml().unwrap();
        let with_unknown = format!("{text}\nextra = 1\n");
        assert!(Theme::parse(&with_unknown, ThemeFormat::Toml).is_err());
        let with_alpha = text.replace("#0C6B62", "#0C6B62FF");
        assert!(Theme::parse(&with_alpha, ThemeFormat::Toml).is_err());
    }
}
