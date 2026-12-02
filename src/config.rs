use std::path::{Path, PathBuf};

use ratatui::style::Color;
use serde::Deserialize;

/// Root client configuration loaded from `~/.config/nvim_vblist_client/config.toml`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub sidebar: SidebarConfig,
    pub colors: ColorConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    pub width: u16,
    pub min_width: u16,
    pub max_width: u16,
    pub visible_on_start: bool,
    #[allow(dead_code)]
    pub show_icons: bool,
    #[allow(dead_code)]
    pub show_git_status: bool,
    #[allow(dead_code)]
    pub show_diagnostics: bool,
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            width: 28,
            min_width: 16,
            max_width: 60,
            visible_on_start: true,
            show_icons: true,
            show_git_status: true,
            show_diagnostics: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ColorConfig {
    pub background: String,
    pub border: String,
    pub tab_header_fg: String,
    pub active_bg: String,
    pub active_fg: String,
    pub inactive_fg: String,
    pub modified_fg: String,
    #[allow(dead_code)]
    pub diag_error: String,
    #[allow(dead_code)]
    pub diag_warn: String,
    #[allow(dead_code)]
    pub git_modified: String,
    #[allow(dead_code)]
    pub git_added: String,
    #[allow(dead_code)]
    pub git_untracked: String,
}

impl Default for ColorConfig {
    fn default() -> Self {
        Self {
            background: "#1e1e2e".to_string(),
            border: "#45475a".to_string(),
            tab_header_fg: "#89b4fa".to_string(),
            active_bg: "#313244".to_string(),
            active_fg: "#cdd6f4".to_string(),
            inactive_fg: "#a6adc8".to_string(),
            modified_fg: "#f9e2af".to_string(),
            diag_error: "#f38ba8".to_string(),
            diag_warn: "#fab387".to_string(),
            git_modified: "#f9e2af".to_string(),
            git_added: "#a6e3a1".to_string(),
            git_untracked: "#94e2d5".to_string(),
        }
    }
}

/// Pre-parsed ratatui `Color` palette derived from `ColorConfig`.
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub background: Color,
    pub border: Color,
    pub tab_header_fg: Color,
    pub active_bg: Color,
    pub active_fg: Color,
    pub inactive_fg: Color,
    pub modified_fg: Color,
    #[allow(dead_code)]
    pub diag_error: Color,
    #[allow(dead_code)]
    pub diag_warn: Color,
    #[allow(dead_code)]
    pub git_modified: Color,
    #[allow(dead_code)]
    pub git_added: Color,
    #[allow(dead_code)]
    pub git_untracked: Color,
}

impl ColorConfig {
    pub fn to_theme(&self) -> ThemeColors {
        let def = ColorConfig::default();
        ThemeColors {
            background: parse_hex_color(&self.background)
                .unwrap_or_else(|| parse_hex_color(&def.background).unwrap()),
            border: parse_hex_color(&self.border)
                .unwrap_or_else(|| parse_hex_color(&def.border).unwrap()),
            tab_header_fg: parse_hex_color(&self.tab_header_fg)
                .unwrap_or_else(|| parse_hex_color(&def.tab_header_fg).unwrap()),
            active_bg: parse_hex_color(&self.active_bg)
                .unwrap_or_else(|| parse_hex_color(&def.active_bg).unwrap()),
            active_fg: parse_hex_color(&self.active_fg)
                .unwrap_or_else(|| parse_hex_color(&def.active_fg).unwrap()),
            inactive_fg: parse_hex_color(&self.inactive_fg)
                .unwrap_or_else(|| parse_hex_color(&def.inactive_fg).unwrap()),
            modified_fg: parse_hex_color(&self.modified_fg)
                .unwrap_or_else(|| parse_hex_color(&def.modified_fg).unwrap()),
            diag_error: parse_hex_color(&self.diag_error)
                .unwrap_or_else(|| parse_hex_color(&def.diag_error).unwrap()),
            diag_warn: parse_hex_color(&self.diag_warn)
                .unwrap_or_else(|| parse_hex_color(&def.diag_warn).unwrap()),
            git_modified: parse_hex_color(&self.git_modified)
                .unwrap_or_else(|| parse_hex_color(&def.git_modified).unwrap()),
            git_added: parse_hex_color(&self.git_added)
                .unwrap_or_else(|| parse_hex_color(&def.git_added).unwrap()),
            git_untracked: parse_hex_color(&self.git_untracked)
                .unwrap_or_else(|| parse_hex_color(&def.git_untracked).unwrap()),
        }
    }
}

impl Config {
    /// Returns the default configuration file path:
    /// `$XDG_CONFIG_HOME/nvim_vblist_client/config.toml` or `~/.config/nvim_vblist_client/config.toml`.
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("nvim_vblist_client/config.toml"));
        }
        std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|home| PathBuf::from(home).join(".config/nvim_vblist_client/config.toml"))
    }

    /// Loads config from the default path, falling back to defaults if the file does not exist
    /// or cannot be parsed.
    pub fn load() -> Self {
        match Self::default_path() {
            Some(path) => Self::load_from_path(&path),
            None => Self::default().normalized(),
        }
    }

    /// Loads config from a specific path, falling back to defaults on I/O or parse failure.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default().normalized();
        };
        Self::parse_str(&raw).unwrap_or_else(|_| Self::default().normalized())
    }

    /// Parses TOML config from a string and normalizes bounds.
    pub fn parse_str(raw: &str) -> Result<Self, toml::de::Error> {
        let cfg: Self = toml::from_str(raw)?;
        Ok(cfg.normalized())
    }

    fn normalized(mut self) -> Self {
        self.sidebar.min_width = self.sidebar.min_width.max(8);
        self.sidebar.max_width = self.sidebar.max_width.max(self.sidebar.min_width);
        self.sidebar.width = self
            .sidebar
            .width
            .clamp(self.sidebar.min_width, self.sidebar.max_width);
        self
    }
}

/// Parses a `#RRGGBB` hex color string into `ratatui::style::Color::Rgb`.
pub fn parse_hex_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::Rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_toml_with_defaults_and_clamps_width() {
        let raw = r##"
[sidebar]
width = 120
min_width = 18
max_width = 50
visible_on_start = false

[colors]
background = "#112233"
"##;
        let cfg = Config::parse_str(raw).expect("parse toml");
        assert_eq!(cfg.sidebar.width, 50);
        assert_eq!(cfg.sidebar.min_width, 18);
        assert_eq!(cfg.sidebar.max_width, 50);
        assert!(!cfg.sidebar.visible_on_start);
        assert!(cfg.sidebar.show_icons);

        let theme = cfg.colors.to_theme();
        assert_eq!(theme.background, Color::Rgb(0x11, 0x22, 0x33));
        assert_eq!(theme.border, Color::Rgb(0x45, 0x47, 0x5a));
    }

    #[test]
    fn parse_hex_color_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_hex_color("#1e1e2e"), Some(Color::Rgb(30, 30, 46)));
        assert_eq!(parse_hex_color("#FFFFFF"), Some(Color::Rgb(255, 255, 255)));
        assert_eq!(parse_hex_color("1e1e2e"), None);
        assert_eq!(parse_hex_color("#123"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
    }
}
