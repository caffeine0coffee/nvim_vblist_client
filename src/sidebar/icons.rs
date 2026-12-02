use std::path::Path;

use ratatui::style::Color;

/// Nerd Font glyph and optional accent color for a buffer entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIcon {
    pub glyph: &'static str,
    pub color: Option<Color>,
}

const DEFAULT_ICON: FileIcon = FileIcon {
    glyph: "\u{f15b}", // 
    color: None,
};

/// Resolves a Nerd Font icon for a buffer using its path (filename / extension) and Neovim filetype.
pub fn icon_for_buffer(path: &str, filetype: &str) -> FileIcon {
    if !path.is_empty() {
        let p = Path::new(path);
        if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && let Some(icon) = icon_for_filename(name)
        {
            return icon;
        }
        if let Some(ext) = p.extension().and_then(|s| s.to_str())
            && let Some(icon) = icon_for_extension(&ext.to_ascii_lowercase())
        {
            return icon;
        }
    }

    if !filetype.is_empty()
        && let Some(icon) = icon_for_filetype(&filetype.to_ascii_lowercase())
    {
        return icon;
    }

    DEFAULT_ICON
}

fn icon_for_filename(name: &str) -> Option<FileIcon> {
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

fn icon_for_extension(ext: &str) -> Option<FileIcon> {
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
        "c" | "h" => Some(FileIcon {
            glyph: "\u{e61e}", // 
            color: Some(Color::Rgb(0x89, 0xb4, 0xfa)),
        }),
        "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => Some(FileIcon {
            glyph: "\u{e61d}", // 
            color: Some(Color::Rgb(0xf3, 0x8b, 0xa8)),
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

fn icon_for_filetype(ft: &str) -> Option<FileIcon> {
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

    #[test]
    fn resolves_by_filename_extension_filetype_and_fallback() {
        assert_eq!(icon_for_buffer("/repo/Cargo.toml", "").glyph, "\u{e68b}");
        assert_eq!(icon_for_buffer("/repo/src/main.rs", "").glyph, "\u{e68b}");
        assert_eq!(icon_for_buffer("/repo/init.lua", "").glyph, "\u{e620}");
        assert_eq!(icon_for_buffer("/repo/Dockerfile", "").glyph, "\u{f308}");
        assert_eq!(icon_for_buffer("", "python").glyph, "\u{e606}");
        assert_eq!(icon_for_buffer("", "").glyph, DEFAULT_ICON.glyph);
    }
}
