use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use soniq_theme::{Theme, ThemeFormat};

const KEYRING_SERVICE: &str = "soniq.soundcloud";
const KEYRING_USER: &str = "oauth_token";

fn default_theme() -> String {
    "soniq.night".into()
}

fn default_volume() -> f32 {
    0.8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme_id: String,
    pub volume: f32,
    pub client_id: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme_id: default_theme(),
            volume: default_volume(),
            client_id: String::new(),
        }
    }
}

pub struct AppPaths {
    pub config_dir: PathBuf,
    pub themes_dir: PathBuf,
    pub settings_file: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("soniq");
        let themes_dir = config_dir.join("themes");
        let settings_file = config_dir.join("settings.toml");
        Self {
            config_dir,
            themes_dir,
            settings_file,
        }
    }
}

pub fn load_settings(path: &Path) -> Settings {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Не удалось определить папку настроек".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Не удалось создать папку настроек: {error}"))?;
    let text = toml::to_string_pretty(settings)
        .map_err(|error| format!("Не удалось сохранить настройки: {error}"))?;
    fs::write(path, text).map_err(|error| format!("Не удалось записать настройки: {error}"))
}

pub fn load_custom_themes(directory: &Path) -> Vec<Theme> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut themes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        let format = match extension.to_ascii_lowercase().as_str() {
            "toml" => ThemeFormat::Toml,
            "json" => ThemeFormat::Json,
            _ => continue,
        };
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(theme) = Theme::parse(&text, format) else {
            continue;
        };
        if theme.validate_custom().is_ok() {
            themes.push(theme);
        }
    }
    themes.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    themes
}

pub fn export_theme(directory: &Path, theme: &Theme) -> Result<PathBuf, String> {
    fs::create_dir_all(directory)
        .map_err(|error| format!("Не удалось создать папку тем: {error}"))?;
    let text = theme
        .to_toml()
        .map_err(|error| format!("Не удалось сериализовать тему: {error}"))?;
    let path = directory.join(format!("{}.toml", theme.id));
    fs::write(&path, text).map_err(|error| format!("Не удалось записать тему: {error}"))?;
    Ok(path)
}

pub fn load_token() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?;
    entry
        .get_password()
        .ok()
        .filter(|token| !token.trim().is_empty())
}

pub fn store_token(token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|error| format!("Системное хранилище недоступно: {error}"))?;
    entry
        .set_password(token)
        .map_err(|error| format!("Не удалось сохранить токен: {error}"))
}

pub fn clear_token() {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_credential();
    }
}
