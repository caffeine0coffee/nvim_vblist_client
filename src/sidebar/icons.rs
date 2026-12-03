use std::collections::HashMap;
use std::path::Path;

use ratatui::style::Color;

use crate::config::{IconConfig, IconOverrideConfig, parse_hex_color};

/// Nerd Font glyph and optional accent color for a buffer entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIcon<'a> {
    pub glyph: &'a str,
    pub color: Option<Color>,
}

const DEFAULT_ICON: FileIcon<'static> = FileIcon {
    glyph: "\u{f15b}", // 
    color: None,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorOverride {
    Rgb(Color),
    /// Explicitly inherit the row foreground color (`color = "reset"` / `"none"`).
    Inherit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ParsedIconOverride {
    glyph: Option<String>,
    color: Option<ColorOverride>,
}

impl ParsedIconOverride {
    fn from_config(cfg: &IconOverrideConfig) -> Option<Self> {
        let glyph = cfg
            .glyph
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let color = cfg.color.as_deref().and_then(parse_icon_color);
        if glyph.is_none() && color.is_none() {
            return None;
        }
        Some(Self { glyph, color })
    }

    fn apply_to<'a>(&'a self, base: FileIcon<'a>) -> FileIcon<'a> {
        let glyph = self.glyph.as_deref().unwrap_or(base.glyph);
        let color = match self.color {
            Some(ColorOverride::Rgb(c)) => Some(c),
            Some(ColorOverride::Inherit) => None,
            None => base.color,
        };
        FileIcon { glyph, color }
    }
}

fn parse_icon_color(raw: &str) -> Option<ColorOverride> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("reset") || trimmed.eq_ignore_ascii_case("none") {
        return Some(ColorOverride::Inherit);
    }
    match parse_hex_color(trimmed)? {
        Color::Reset => Some(ColorOverride::Inherit),
        other => Some(ColorOverride::Rgb(other)),
    }
}

/// Resolves buffer icons by combining user-configured overrides from `config.toml`
/// with built-in Nerd Font defaults.
#[derive(Debug, Clone, Default)]
pub struct IconResolver {
    default: Option<ParsedIconOverride>,
    filename: HashMap<String, ParsedIconOverride>,
    ext: HashMap<String, ParsedIconOverride>,
    filetype: HashMap<String, ParsedIconOverride>,
}

impl IconResolver {
    pub fn from_config(cfg: &IconConfig) -> Self {
        let default = cfg.default.as_ref().and_then(ParsedIconOverride::from_config);

        let filename = cfg
            .filename
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim().to_ascii_lowercase();
                if key.is_empty() {
                    return None;
                }
                ParsedIconOverride::from_config(v).map(|ov| (key, ov))
            })
            .collect();

        let ext = cfg
            .ext
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim().trim_start_matches('.').to_ascii_lowercase();
                if key.is_empty() {
                    return None;
                }
                ParsedIconOverride::from_config(v).map(|ov| (key, ov))
            })
            .collect();

        let filetype = cfg
            .filetype
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim().to_ascii_lowercase();
                if key.is_empty() {
                    return None;
                }
                ParsedIconOverride::from_config(v).map(|ov| (key, ov))
            })
            .collect();

        Self {
            default,
            filename,
            ext,
            filetype,
        }
    }

    /// Resolves a Nerd Font icon for a buffer, applying user overrides over built-in defaults.
    ///
    /// Override precedence: `filename` > `ext` > `filetype` > `default` (for unmatched files).
    pub fn resolve<'a>(&'a self, path: &str, filetype: &str) -> FileIcon<'a> {
        let builtin = builtin_icon_for_buffer(path, filetype);

        let mut user_override: Option<&ParsedIconOverride> = None;
        if !path.is_empty() {
            let p = Path::new(path);
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                user_override = self.filename.get(&name.to_ascii_lowercase());
            }
            if user_override.is_none()
                && let Some(ext) = p.extension().and_then(|s| s.to_str())
            {
                user_override = self.ext.get(&ext.to_ascii_lowercase());
            }
        }
        if user_override.is_none() && !filetype.is_empty() {
            user_override = self.filetype.get(&filetype.to_ascii_lowercase());
        }

        if let Some(ov) = user_override {
            let base = builtin.unwrap_or(DEFAULT_ICON);
            return ov.apply_to(base);
        }

        if let Some(base) = builtin {
            return base;
        }

        if let Some(def_ov) = &self.default {
            return def_ov.apply_to(DEFAULT_ICON);
        }

        DEFAULT_ICON
    }
}

/// Resolves a built-in Nerd Font icon for a buffer using its path (filename / extension)
/// and Neovim filetype.
#[cfg(test)]
pub fn icon_for_buffer(path: &str, filetype: &str) -> FileIcon<'static> {
    builtin_icon_for_buffer(path, filetype).unwrap_or(DEFAULT_ICON)
}

fn builtin_icon_for_buffer(path: &str, filetype: &str) -> Option<FileIcon<'static>> {
    if !path.is_empty() {
        let p = Path::new(path);
        if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && let Some(icon) = icon_for_filename(name)
        {
            return Some(icon);
        }
        if let Some(ext) = p.extension().and_then(|s| s.to_str())
            && let Some(icon) = icon_for_extension(&ext.to_ascii_lowercase())
        {
            return Some(icon);
        }
    }

    if !filetype.is_empty()
        && let Some(icon) = icon_for_filetype(&filetype.to_ascii_lowercase())
    {
        return Some(icon);
    }

    None
}

fn icon_for_filename(name: &str) -> Option<FileIcon<'static>> {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "cargo.toml" | "cargo.lock" => Some(FileIcon {
            glyph: "\u{e68b}", // 
            color: Some(Color::Rgb(0xde, 0xa5, 0x84)),
        }),
        "package.json" | "package-lock.json" => Some(FileIcon {
            glyph: "\u{e718}", // 
            color: Some(Color::Rgb(0xa6, 0xe3, 0xa1)),
        }),
        "tsconfig.json" => Some(FileIcon {
            glyph: "\u{e628}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "dockerfile" | "docker-compose.yml" | "docker-compose.yaml" | "compose.yml"
        | "compose.yaml" => Some(FileIcon {
            glyph: "\u{f308}", // 
            color: Some(Color::Rgb(0x74, 0xc7, 0xec)),
        }),
        "makefile" | "cmakelists.txt" | "justfile" => Some(FileIcon {
            glyph: "\u{e673}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        ".gitignore" | ".gitconfig" | ".gitattributes" | ".gitmodules" => Some(FileIcon {
            glyph: "\u{e702}", // 
            color: Some(Color::Rgb(0xf3, 0x8b, 0xa8)),
        }),
        "readme" | "readme.md" | "readme.txt" => Some(FileIcon {
            glyph: "\u{e609}", // 
            color: Some(Color::Rgb(0x89, 0xdc, 0xeb)),
        }),
        "license" | "license.md" | "license.txt" => Some(FileIcon {
            glyph: "\u{e60a}", // 
            color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
        }),
        ".env" | ".env.local" | ".env.example" | ".env.development" | ".env.production" => {
            Some(FileIcon {
                glyph: "\u{f462}", // 
                color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
            })
        }
        "go.mod" | "go.sum" => Some(FileIcon {
            glyph: "\u{e627}", // 
            color: Some(Color::Rgb(0x74, 0xc7, 0xec)),
        }),
        "flake.nix" | "flake.lock" => Some(FileIcon {
            glyph: "\u{f313}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        _ => None,
    }
}

fn icon_for_extension(ext: &str) -> Option<FileIcon<'static>> {
    match ext {
        "rs" => Some(FileIcon {
            glyph: "\u{e68b}", // 
            color: Some(Color::Rgb(0xde, 0xa5, 0x84)),
        }),
        "lua" => Some(FileIcon {
            glyph: "\u{e620}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "py" | "pyi" | "pyw" => Some(FileIcon {
            glyph: "\u{e606}", // 
            color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
        }),
        "js" | "mjs" | "cjs" => Some(FileIcon {
            glyph: "\u{e60c}", // 
            color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
        }),
        "jsx" | "tsx" => Some(FileIcon {
            glyph: "\u{e7ba}", // 
            color: Some(Color::Rgb(0x74, 0xc7, 0xec)),
        }),
        "ts" | "mts" | "cts" => Some(FileIcon {
            glyph: "\u{e628}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "go" => Some(FileIcon {
            glyph: "\u{e627}", // 
            color: Some(Color::Rgb(0x74, 0xc7, 0xec)),
        }),
        "c" => Some(FileIcon {
            glyph: "\u{e61e}", //  (nf-custom-c)
            color: Some(Color::Rgb(0x74, 0xc7, 0xec)),
        }),
        "cc" | "cpp" | "cxx" => Some(FileIcon {
            glyph: "\u{e61d}", //  (nf-custom-cpp)
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "h" | "hh" | "hpp" | "hxx" => Some(FileIcon {
            glyph: "\u{f0fd}", //  (nf-fa-h_square)
            color: Some(Color::Rgb(0xcb, 0xa6, 0xf7)),
        }),
        "java" => Some(FileIcon {
            glyph: "\u{e256}", // 
            color: Some(Color::Rgb(0xf3, 0x8b, 0xa8)),
        }),
        "kt" | "kts" => Some(FileIcon {
            glyph: "\u{e634}", // 
            color: Some(Color::Rgb(0xcb, 0xa6, 0xf7)),
        }),
        "rb" => Some(FileIcon {
            glyph: "\u{e791}", // 
            color: Some(Color::Rgb(0xf3, 0x8b, 0xa8)),
        }),
        "php" => Some(FileIcon {
            glyph: "\u{e608}", // 
            color: Some(Color::Rgb(0xcb, 0xa6, 0xf7)),
        }),
        "swift" => Some(FileIcon {
            glyph: "\u{e755}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        "zig" => Some(FileIcon {
            glyph: "\u{e6a9}", // 
            color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
        }),
        "cs" => Some(FileIcon {
            glyph: "\u{e648}", // 
            color: Some(Color::Rgb(0xa6, 0xe3, 0xa1)),
        }),
        "sh" | "bash" | "zsh" | "fish" => Some(FileIcon {
            glyph: "\u{e795}", // 
            color: Some(Color::Rgb(0xa6, 0xe3, 0xa1)),
        }),
        "vim" => Some(FileIcon {
            glyph: "\u{e62b}", // 
            color: Some(Color::Rgb(0xa6, 0xe3, 0xa1)),
        }),
        "html" | "htm" => Some(FileIcon {
            glyph: "\u{e736}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        "css" => Some(FileIcon {
            glyph: "\u{e749}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "scss" | "sass" => Some(FileIcon {
            glyph: "\u{e603}", // 
            color: Some(Color::Rgb(0xf5, 0xc2, 0xe7)),
        }),
        "vue" => Some(FileIcon {
            glyph: "\u{e6a0}", // 
            color: Some(Color::Rgb(0xa6, 0xe3, 0xa1)),
        }),
        "svelte" => Some(FileIcon {
            glyph: "\u{e697}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        "json" | "jsonc" => Some(FileIcon {
            glyph: "\u{e60b}", // 
            color: Some(Color::Rgb(0xf9, 0xe2, 0xaf)),
        }),
        "toml" => Some(FileIcon {
            glyph: "\u{e6b2}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        "yaml" | "yml" => Some(FileIcon {
            glyph: "\u{e615}", // 
            color: Some(Color::Rgb(0xcb, 0xa6, 0xf7)),
        }),
        "xml" | "svg" => Some(FileIcon {
            glyph: "\u{e60e}", // 
            color: Some(Color::Rgb(0xfa, 0xb3, 0x87)),
        }),
        "md" | "markdown" | "mdx" => Some(FileIcon {
            glyph: "\u{e609}", // 
            color: Some(Color::Rgb(0x89, 0xdc, 0xeb)),
        }),
        "sql" => Some(FileIcon {
            glyph: "\u{e706}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "nix" => Some(FileIcon {
            glyph: "\u{f313}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "txt" | "log" => Some(FileIcon {
            glyph: "\u{f15c}", // 
            color: Some(Color::Rgb(0xba, 0xc2, 0xde)),
        }),
        "lock" => Some(FileIcon {
            glyph: "\u{f023}", // 
            color: Some(Color::Rgb(0x93, 0x99, 0xb2)),
        }),
        "conf" | "cfg" | "ini" => Some(FileIcon {
            glyph: "\u{e615}", // 
            color: Some(Color::Rgb(0x93, 0x99, 0xb2)),
        }),
        _ => None,
    }
}

fn icon_for_filetype(ft: &str) -> Option<FileIcon<'static>> {
    match ft {
        "rust" => icon_for_extension("rs"),
        "lua" => icon_for_extension("lua"),
        "python" => icon_for_extension("py"),
        "javascript" => icon_for_extension("js"),
        "javascriptreact" => icon_for_extension("jsx"),
        "typescript" => icon_for_extension("ts"),
        "typescriptreact" => icon_for_extension("tsx"),
        "go" | "gomod" | "gosum" => icon_for_extension("go"),
        "c" => icon_for_extension("c"),
        "cpp" => icon_for_extension("cpp"),
        "java" => icon_for_extension("java"),
        "kotlin" => icon_for_extension("kt"),
        "ruby" => icon_for_extension("rb"),
        "php" => icon_for_extension("php"),
        "swift" => icon_for_extension("swift"),
        "zig" => icon_for_extension("zig"),
        "cs" => icon_for_extension("cs"),
        "sh" | "bash" | "zsh" | "fish" => icon_for_extension("sh"),
        "vim" => icon_for_extension("vim"),
        "html" => icon_for_extension("html"),
        "css" => icon_for_extension("css"),
        "scss" | "sass" => icon_for_extension("scss"),
        "vue" => icon_for_extension("vue"),
        "svelte" => icon_for_extension("svelte"),
        "json" | "jsonc" => icon_for_extension("json"),
        "toml" => icon_for_extension("toml"),
        "yaml" => icon_for_extension("yaml"),
        "xml" => icon_for_extension("xml"),
        "markdown" => icon_for_extension("md"),
        "sql" => icon_for_extension("sql"),
        "nix" => icon_for_extension("nix"),
        "dockerfile" => icon_for_filename("dockerfile"),
        "make" => icon_for_filename("makefile"),
        "gitcommit" | "gitconfig" | "gitignore" => icon_for_filename(".gitignore"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn resolves_by_filename_extension_filetype_and_fallback() {
        assert_eq!(icon_for_buffer("/repo/Cargo.toml", "").glyph, "\u{e68b}");
        assert_eq!(icon_for_buffer("/repo/src/main.rs", "").glyph, "\u{e68b}");
        assert_eq!(icon_for_buffer("/repo/init.lua", "").glyph, "\u{e620}");
        assert_eq!(icon_for_buffer("/repo/Dockerfile", "").glyph, "\u{f308}");
        assert_eq!(icon_for_buffer("", "python").glyph, "\u{e606}");
        assert_eq!(icon_for_buffer("", "").glyph, DEFAULT_ICON.glyph);
    }

    #[test]
    fn distinguishes_c_cpp_and_header_defaults() {
        let c = icon_for_buffer("/repo/main.c", "c");
        let cpp = icon_for_buffer("/repo/main.cpp", "cpp");
        let h = icon_for_buffer("/repo/main.h", "c");
        let hpp = icon_for_buffer("/repo/main.hpp", "cpp");

        assert_eq!(c.glyph, "\u{e61e}");
        assert_eq!(c.color, Some(Color::Rgb(0x74, 0xc7, 0xec)));

        assert_eq!(cpp.glyph, "\u{e61d}");
        assert_eq!(cpp.color, Some(Color::Rgb(0x89, 0xb4, 0xfa)));

        assert_eq!(h.glyph, "\u{f0fd}");
        assert_eq!(h.color, Some(Color::Rgb(0xcb, 0xa6, 0xf7)));
        assert_eq!(hpp, h);
    }

    #[test]
    fn resolver_applies_partial_and_full_config_overrides_with_precedence() {
        let cfg = Config::parse_str(
            r##"
[icons.default]
glyph = "?"
color = "#6c7086"

[icons.ext.".cpp"]
color = "#a6e3a1"

[icons.ext.h]
glyph = "H"
color = "reset"

[icons.filename."special.h"]
glyph = "S"
color = "#f9e2af"

[icons.filetype.python]
color = "#ff0000"
"##,
        )
        .expect("parse icon overrides");

        let resolver = IconResolver::from_config(&cfg.icons);

        // Color-only override keeps built-in glyph (and leading dot on ext is normalized).
        let cpp = resolver.resolve("/repo/node.cpp", "cpp");
        assert_eq!(cpp.glyph, "\u{e61d}");
        assert_eq!(cpp.color, Some(Color::Rgb(0xa6, 0xe3, 0xa1)));

        // Glyph + "reset" color clears built-in accent so row fg is inherited.
        let h = resolver.resolve("/repo/node.H", "cpp");
        assert_eq!(h.glyph, "H");
        assert_eq!(h.color, None);

        // Filename override takes precedence over extension override.
        let special_h = resolver.resolve("/repo/Special.h", "cpp");
        assert_eq!(special_h.glyph, "S");
        assert_eq!(special_h.color, Some(Color::Rgb(0xf9, 0xe2, 0xaf)));

        // Filetype override applies when neither filename nor extension override matches.
        let py = resolver.resolve("/repo/script.py", "python");
        assert_eq!(py.glyph, "\u{e606}");
        assert_eq!(py.color, Some(Color::Rgb(0xff, 0x00, 0x00)));

        // Unmatched files fall back to [icons.default], while built-in matched files do not.
        let unknown = resolver.resolve("/repo/data.unknown", "");
        assert_eq!(unknown.glyph, "?");
        assert_eq!(unknown.color, Some(Color::Rgb(0x6c, 0x70, 0x86)));

        let rs = resolver.resolve("/repo/lib.rs", "rust");
        assert_eq!(rs, icon_for_buffer("/repo/lib.rs", "rust"));
    }
}
