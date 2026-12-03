use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ratatui::style::Color;
use rmpv::Value;
use serde::Deserialize;

/// Root client configuration loaded from `~/.config/nvim_vblist_client/config.toml`.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub sidebar: SidebarConfig,
    pub colors: ColorConfig,
    pub icons: IconConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    pub width: u16,
    pub min_width: u16,
    pub max_width: u16,
    pub visible_on_start: bool,
    pub show_icons: bool,
    pub show_git_status: bool,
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

/// Strategy for resolving sidebar colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorSource {
    /// Follow the active Neovim colorscheme automatically, allowing per-key overrides in `config.toml`.
    #[default]
    Nvim,
    /// Use only `config.toml` values (falling back to built-in Catppuccin Mocha defaults).
    Config,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ColorConfig {
    pub source: ColorSource,
    pub background: Option<String>,
    pub border: Option<String>,
    pub tab_header_fg: Option<String>,
    pub active_bg: Option<String>,
    pub active_fg: Option<String>,
    pub inactive_fg: Option<String>,
    pub modified_fg: Option<String>,
    pub diag_error: Option<String>,
    pub diag_warn: Option<String>,
    pub git_modified: Option<String>,
    pub git_added: Option<String>,
    pub git_untracked: Option<String>,
}

/// Optional per-filename / per-extension / per-filetype / default icon overrides from `config.toml`.
#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct IconConfig {
    pub default: Option<IconOverrideConfig>,
    pub ext: HashMap<String, IconOverrideConfig>,
    pub filename: HashMap<String, IconOverrideConfig>,
    pub filetype: HashMap<String, IconOverrideConfig>,
}

/// Glyph and/or color override for a single icon rule.
#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct IconOverrideConfig {
    pub glyph: Option<String>,
    pub color: Option<String>,
}

/// Colors dynamically extracted from the active Neovim colorscheme via `sidebar:colors`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NvimColorPalette {
    pub background: Option<Color>,
    pub border: Option<Color>,
    pub tab_header_fg: Option<Color>,
    pub active_bg: Option<Color>,
    pub active_fg: Option<Color>,
    pub inactive_fg: Option<Color>,
    pub modified_fg: Option<Color>,
    pub diag_error: Option<Color>,
    pub diag_warn: Option<Color>,
    pub git_modified: Option<Color>,
    pub git_added: Option<Color>,
    pub git_untracked: Option<Color>,
}

impl NvimColorPalette {
    /// Parses a `sidebar:colors` msgpack map emitted by `bridge.lua`.
    pub fn from_rpc_value(val: &Value) -> Option<Self> {
        let map = val.as_map()?;
        let mut palette = Self::default();
        for (k, v) in map {
            let Some(key) = k.as_str() else {
                continue;
            };
            let parsed = parse_rpc_color(v);
            match key {
                "background" => palette.background = parsed,
                "border" => palette.border = parsed,
                "tab_header_fg" => palette.tab_header_fg = parsed,
                "active_bg" => palette.active_bg = parsed,
                "active_fg" => palette.active_fg = parsed,
                "inactive_fg" => palette.inactive_fg = parsed,
                "modified_fg" => palette.modified_fg = parsed,
                "diag_error" => palette.diag_error = parsed,
                "diag_warn" => palette.diag_warn = parsed,
                "git_modified" => palette.git_modified = parsed,
                "git_added" => palette.git_added = parsed,
                "git_untracked" => palette.git_untracked = parsed,
                _ => {}
            }
        }
        Some(palette)
    }
}

fn parse_rpc_color(val: &Value) -> Option<Color> {
    let map = val.as_map()?;
    let mut kind: Option<&str> = None;
    let mut num: Option<u64> = None;
    for (k, v) in map {
        match k.as_str() {
            Some("kind") => kind = v.as_str(),
            Some("value") => num = v.as_u64(),
            _ => {}
        }
    }
    match kind? {
        "rgb" => {
            let rgb = num? as u32;
            Some(Color::Rgb(
                ((rgb >> 16) & 0xFF) as u8,
                ((rgb >> 8) & 0xFF) as u8,
                (rgb & 0xFF) as u8,
            ))
        }
        "indexed" => {
            let idx = num?;
            u8::try_from(idx).ok().map(Color::Indexed)
        }
        "reset" => Some(Color::Reset),
        _ => None,
    }
}

/// Pre-parsed ratatui `Color` palette derived from `ColorConfig` and optional Neovim colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeColors {
    pub background: Color,
    pub border: Color,
    pub tab_header_fg: Color,
    pub active_bg: Color,
    pub active_fg: Color,
    pub inactive_fg: Color,
    pub modified_fg: Color,
    pub diag_error: Color,
    pub diag_warn: Color,
    pub git_modified: Color,
    pub git_added: Color,
    pub git_untracked: Color,
}

impl ThemeColors {
    /// Built-in fallback palette (Catppuccin Mocha).
    pub const fn default_palette() -> Self {
        Self {
            background: Color::Rgb(0x1e, 0x1e, 0x2e),
            border: Color::Rgb(0x45, 0x47, 0x5a),
            tab_header_fg: Color::Rgb(0x89, 0xb4, 0xfa),
            active_bg: Color::Rgb(0x31, 0x32, 0x44),
            active_fg: Color::Rgb(0xcd, 0xd6, 0xf4),
            inactive_fg: Color::Rgb(0xa6, 0xad, 0xc8),
            modified_fg: Color::Rgb(0xf9, 0xe2, 0xaf),
            diag_error: Color::Rgb(0xf3, 0x8b, 0xa8),
            diag_warn: Color::Rgb(0xfa, 0xb3, 0x87),
            git_modified: Color::Rgb(0xf9, 0xe2, 0xaf),
            git_added: Color::Rgb(0xa6, 0xe3, 0xa1),
            git_untracked: Color::Rgb(0x94, 0xe2, 0xd5),
        }
    }
}

impl Default for ThemeColors {
    fn default() -> Self {
        Self::default_palette()
    }
}

impl ColorConfig {
    /// Resolves `ThemeColors` using `config.toml` and (when `source == ColorSource::Nvim`)
    /// the latest Neovim colorscheme palette.
    ///
    /// Precedence: explicit `config.toml` color > Neovim color > built-in default.
    pub fn resolve_theme(&self, nvim: Option<&NvimColorPalette>) -> ThemeColors {
        let def = ThemeColors::default_palette();
        let nvim = if self.source == ColorSource::Nvim {
            nvim
        } else {
            None
        };

        let pick = |cfg_val: &Option<String>, nvim_val: Option<Color>, fallback: Color| -> Color {
            cfg_val
                .as_deref()
                .and_then(parse_hex_color)
                .or(nvim_val)
                .unwrap_or(fallback)
        };

        ThemeColors {
            background: pick(&self.background, nvim.and_then(|p| p.background), def.background),
            border: pick(&self.border, nvim.and_then(|p| p.border), def.border),
            tab_header_fg: pick(
                &self.tab_header_fg,
                nvim.and_then(|p| p.tab_header_fg),
                def.tab_header_fg,
            ),
            active_bg: pick(&self.active_bg, nvim.and_then(|p| p.active_bg), def.active_bg),
            active_fg: pick(&self.active_fg, nvim.and_then(|p| p.active_fg), def.active_fg),
            inactive_fg: pick(
                &self.inactive_fg,
                nvim.and_then(|p| p.inactive_fg),
                def.inactive_fg,
            ),
            modified_fg: pick(
                &self.modified_fg,
                nvim.and_then(|p| p.modified_fg),
                def.modified_fg,
            ),
            diag_error: pick(&self.diag_error, nvim.and_then(|p| p.diag_error), def.diag_error),
            diag_warn: pick(&self.diag_warn, nvim.and_then(|p| p.diag_warn), def.diag_warn),
            git_modified: pick(
                &self.git_modified,
                nvim.and_then(|p| p.git_modified),
                def.git_modified,
            ),
            git_added: pick(&self.git_added, nvim.and_then(|p| p.git_added), def.git_added),
            git_untracked: pick(
                &self.git_untracked,
                nvim.and_then(|p| p.git_untracked),
                def.git_untracked,
            ),
        }
    }

    pub fn to_theme(&self) -> ThemeColors {
        self.resolve_theme(None)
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

/// Parses a `#RRGGBB` hex color string (or `"reset"` for terminal default/transparent)
/// into `ratatui::style::Color`.
pub fn parse_hex_color(s: &str) -> Option<Color> {
    let trimmed = s.trim();
    if trimmed.eq_ignore_ascii_case("reset") {
        return Some(Color::Reset);
    }
    let hex = trimmed.strip_prefix('#')?;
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
        assert_eq!(cfg.colors.source, ColorSource::Nvim);

        let theme = cfg.colors.to_theme();
        assert_eq!(theme.background, Color::Rgb(0x11, 0x22, 0x33));
        assert_eq!(theme.border, Color::Rgb(0x45, 0x47, 0x5a));
    }

    #[test]
    fn resolves_nvim_palette_with_partial_config_overrides_and_source_switch() {
        let palette = NvimColorPalette {
            background: Some(Color::Reset),
            border: Some(Color::Rgb(0x22, 0x33, 0x44)),
            active_bg: Some(Color::Indexed(236)),
            ..Default::default()
        };

        // Default source = "nvim": explicit config overrides Neovim, unspecified falls back to Neovim,
        // and missing Neovim fields fall back to built-in defaults.
        let cfg_nvim = Config::parse_str(
            r##"
[colors]
border = "#aa00bb"
"##,
        )
        .expect("parse nvim source toml");
        let resolved = cfg_nvim.colors.resolve_theme(Some(&palette));
        assert_eq!(resolved.background, Color::Reset);
        assert_eq!(resolved.border, Color::Rgb(0xaa, 0x00, 0xbb));
        assert_eq!(resolved.active_bg, Color::Indexed(236));
        assert_eq!(resolved.diag_error, ThemeColors::default_palette().diag_error);

        // source = "config": ignores Neovim palette completely.
        let cfg_manual = Config::parse_str(
            r##"
[colors]
source = "config"
border = "#aa00bb"
"##,
        )
        .expect("parse config source toml");
        assert_eq!(cfg_manual.colors.source, ColorSource::Config);
        let resolved_manual = cfg_manual.colors.resolve_theme(Some(&palette));
        assert_eq!(
            resolved_manual.background,
            ThemeColors::default_palette().background
        );
        assert_eq!(resolved_manual.border, Color::Rgb(0xaa, 0x00, 0xbb));
        assert_eq!(
            resolved_manual.active_bg,
            ThemeColors::default_palette().active_bg
        );
    }

    #[test]
    fn parses_nvim_color_palette_from_rpc_value() {
        let payload = Value::Map(vec![
            (
                Value::from("background"),
                Value::Map(vec![(Value::from("kind"), Value::from("reset"))]),
            ),
            (
                Value::from("border"),
                Value::Map(vec![
                    (Value::from("kind"), Value::from("rgb")),
                    (Value::from("value"), Value::from(0x123456_u64)),
                ]),
            ),
            (
                Value::from("active_bg"),
                Value::Map(vec![
                    (Value::from("kind"), Value::from("indexed")),
                    (Value::from("value"), Value::from(240_u64)),
                ]),
            ),
        ]);
        let palette = NvimColorPalette::from_rpc_value(&payload).expect("parse palette");
        assert_eq!(palette.background, Some(Color::Reset));
        assert_eq!(palette.border, Some(Color::Rgb(0x12, 0x34, 0x56)));
        assert_eq!(palette.active_bg, Some(Color::Indexed(240)));
        assert_eq!(palette.diag_error, None);
    }

    #[test]
    fn parse_hex_color_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_hex_color("#1e1e2e"), Some(Color::Rgb(30, 30, 46)));
        assert_eq!(parse_hex_color("#FFFFFF"), Some(Color::Rgb(255, 255, 255)));
        assert_eq!(parse_hex_color("reset"), Some(Color::Reset));
        assert_eq!(parse_hex_color("RESET"), Some(Color::Reset));
        assert_eq!(parse_hex_color("1e1e2e"), None);
        assert_eq!(parse_hex_color("#123"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
    }

    #[test]
    fn parses_icons_config() {
        let raw = r##"
[icons.default]
glyph = "?"
color = "reset"

[icons.ext.h]
glyph = "H"
color = "#cba6f7"

[icons.ext.cpp]
color = "#89b4fa"

[icons.filename."Makefile"]
color = "#fab387"

[icons.filetype.python]
glyph = "P"
"##;
        let cfg = Config::parse_str(raw).expect("parse icons config");
        assert_eq!(
            cfg.icons.default.as_ref().and_then(|d| d.glyph.as_deref()),
            Some("?")
        );
        assert_eq!(
            cfg.icons.default.as_ref().and_then(|d| d.color.as_deref()),
            Some("reset")
        );
        assert_eq!(
            cfg.icons.ext.get("h").and_then(|v| v.glyph.as_deref()),
            Some("H")
        );
        assert_eq!(
            cfg.icons.ext.get("h").and_then(|v| v.color.as_deref()),
            Some("#cba6f7")
        );
        assert_eq!(cfg.icons.ext.get("cpp").and_then(|v| v.glyph.as_deref()), None);
        assert_eq!(
            cfg.icons.ext.get("cpp").and_then(|v| v.color.as_deref()),
            Some("#89b4fa")
        );
        assert_eq!(
            cfg.icons
                .filename
                .get("Makefile")
                .and_then(|v| v.color.as_deref()),
            Some("#fab387")
        );
        assert_eq!(
            cfg.icons
                .filetype
                .get("python")
                .and_then(|v| v.glyph.as_deref()),
            Some("P")
        );
    }
}
