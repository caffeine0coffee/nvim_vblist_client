use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Widget;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::config::ThemeColors;
use crate::input::mouse::{CLOSE_BUTTON_MIN_WIDTH, SidebarDragPreview};
use crate::sidebar::SidebarState;
use crate::sidebar::git::GitFileStatus;
use crate::sidebar::model::{DisplayLabel, SidebarItem};

const MIN_NAME_COLS: usize = 4;

/// Renders the vertical buffer list sidebar (Tabpage -> Tab-scoped Buffer List).
pub struct SidebarView<'a> {
    sidebar: &'a SidebarState,
    theme: &'a ThemeColors,
    focused: bool,
    drag_preview: Option<SidebarDragPreview>,
}

impl<'a> SidebarView<'a> {
    pub fn new(
        sidebar: &'a SidebarState,
        theme: &'a ThemeColors,
        focused: bool,
        drag_preview: Option<SidebarDragPreview>,
    ) -> Self {
        Self {
            sidebar,
            theme,
            focused,
            drag_preview,
        }
    }
}

#[derive(Debug, Clone)]
struct Badge {
    order: u8,
    text: String,
    style: Style,
}

impl Widget for SidebarView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        let base_style = Style::default()
            .fg(self.theme.inactive_fg)
            .bg(self.theme.background);

        // Fill sidebar background cleanly.
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_symbol(" ");
                    cell.set_style(base_style);
                }
            }
        }

        let items = self.sidebar.model.items();
        let labels = self.sidebar.model.display_labels();
        let start = self.sidebar.scroll_offset.min(items.len());
        let width = area.width as usize;
        let show_close = area.width >= CLOSE_BUTTON_MIN_WIDTH;

        for (row_offset, item) in items[start..].iter().take(area.height as usize).enumerate() {
            let y = area.y + row_offset as u16;
            let abs_index = start + row_offset;
            let is_selected = self.focused && abs_index == self.sidebar.selected_index;
            let is_drag_target = self
                .drag_preview
                .is_some_and(|p| p.current_row == row_offset as u16 && p.start_row != p.current_row);
            let is_drag_source = self
                .drag_preview
                .is_some_and(|p| p.start_row == row_offset as u16);

            match item {
                SidebarItem::TabHeader {
                    tab_nr, is_current, ..
                } => {
                    let bg = if is_selected || is_drag_target {
                        self.theme.active_bg
                    } else {
                        self.theme.background
                    };
                    let fg = if is_selected {
                        self.theme.active_fg
                    } else if *is_current {
                        self.theme.tab_header_fg
                    } else {
                        self.theme.inactive_fg
                    };
                    let mut style = Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD);
                    if is_drag_target {
                        style = style.add_modifier(Modifier::UNDERLINED);
                    }
                    if is_drag_source {
                        style = style.add_modifier(Modifier::DIM);
                    }
                    if is_selected || is_drag_target {
                        fill_row_bg(buf, area.x, y, area.width, style);
                    }

                    let close_w = if show_close { 2 } else { 0 };
                    let label = format!(" ▼ Tab {}", tab_nr);
                    let truncated = truncate_to_width(&label, width.saturating_sub(close_w));
                    buf.set_string(area.x, y, &truncated, style);

                    if show_close {
                        let close_style = Style::default().fg(self.theme.border).bg(bg);
                        buf.set_string(area.x + area.width - 1, y, "×", close_style);
                    }
                }

                SidebarItem::BufferEntry {
                    buf_id,
                    is_current,
                    is_visible_in_tab,
                    ..
                } => {
                    let highlight_row = *is_current || is_selected || is_drag_target;
                    let bg = if highlight_row {
                        self.theme.active_bg
                    } else {
                        self.theme.background
                    };
                    let fg = if *is_current || *is_visible_in_tab || is_selected {
                        self.theme.active_fg
                    } else {
                        self.theme.inactive_fg
                    };
                    let mut style = Style::default().fg(fg).bg(bg);
                    if *is_current || is_selected {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if is_drag_target {
                        style = style.add_modifier(Modifier::UNDERLINED);
                    }
                    if is_drag_source {
                        style = style.add_modifier(Modifier::DIM);
                    }

                    if highlight_row {
                        fill_row_bg(buf, area.x, y, area.width, style);
                    }

                    let mut parent_style = Style::default().fg(self.theme.inactive_fg).bg(bg);
                    if is_drag_target {
                        parent_style = parent_style.add_modifier(Modifier::UNDERLINED);
                    }
                    if is_drag_source {
                        parent_style = parent_style.add_modifier(Modifier::DIM);
                    }

                    let prefix = if is_selected {
                        " ▸ "
                    } else if *is_current {
                        " • "
                    } else {
                        "   "
                    };

                    let info = self.sidebar.model.buffer(*buf_id);
                    let fallback_label = DisplayLabel {
                        parent: None,
                        filename: format!("[Buf {}]", buf_id),
                    };
                    let label = labels.get(buf_id).unwrap_or(&fallback_label);

                    let icon = if self.sidebar.show_icons {
                        let file_icon = match info {
                            Some(b) => self.sidebar.icons.resolve(&b.name, &b.filetype),
                            None => self.sidebar.icons.resolve("", ""),
                        };
                        let mut icon_style =
                            Style::default().fg(file_icon.color.unwrap_or(fg)).bg(bg);
                        if is_drag_source {
                            icon_style = icon_style.add_modifier(Modifier::DIM);
                        }
                        Some((file_icon.glyph, icon_style))
                    } else {
                        None
                    };

                    // Collect right-side badges in priority order (highest priority kept when narrow).
                    let mut prioritized_badges: Vec<Badge> = Vec::new();
                    if let Some(b) = info {
                        if b.modified {
                            prioritized_badges.push(Badge {
                                order: 3,
                                text: "●".to_string(),
                                style: Style::default().fg(self.theme.modified_fg).bg(bg),
                            });
                        }
                        if self.sidebar.show_git_status
                            && let Some(git_st) = self.sidebar.git.status_for_path(&b.name)
                        {
                            let git_color = match git_st {
                                GitFileStatus::Modified => self.theme.git_modified,
                                GitFileStatus::Added => self.theme.git_added,
                                GitFileStatus::Untracked => self.theme.git_untracked,
                            };
                            prioritized_badges.push(Badge {
                                order: 2,
                                text: git_st.badge().to_string(),
                                style: Style::default().fg(git_color).bg(bg),
                            });
                        }
                        if self.sidebar.show_diagnostics {
                            if b.diag_error > 0 {
                                prioritized_badges.push(Badge {
                                    order: 0,
                                    text: format!("E{}", b.diag_error),
                                    style: Style::default().fg(self.theme.diag_error).bg(bg),
                                });
                            }
                            if b.diag_warn > 0 {
                                prioritized_badges.push(Badge {
                                    order: 1,
                                    text: format!("W{}", b.diag_warn),
                                    style: Style::default().fg(self.theme.diag_warn).bg(bg),
                                });
                            }
                        }
                    }

                    render_buffer_row(
                        buf,
                        area.x,
                        y,
                        width,
                        prefix,
                        icon,
                        label,
                        prioritized_badges,
                        show_close,
                        style,
                        parent_style,
                        Style::default().fg(self.theme.border).bg(bg),
                    );
                }
            }
        }
    }
}

fn fill_row_bg(buf: &mut Buffer, x: u16, y: u16, width: u16, style: Style) {
    for col in x..x + width {
        if let Some(cell) = buf.cell_mut((col, y)) {
            cell.set_style(style);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_buffer_row(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    width: usize,
    prefix: &str,
    icon: Option<(&str, Style)>,
    label: &DisplayLabel,
    prioritized_badges: Vec<Badge>,
    show_close: bool,
    text_style: Style,
    parent_style: Style,
    close_style: Style,
) {
    let prefix_w = UnicodeWidthStr::width(prefix);
    if width <= prefix_w {
        let p = truncate_to_width(prefix, width);
        buf.set_string(x, y, &p, text_style);
        return;
    }

    buf.set_string(x, y, prefix, text_style);
    let mut cursor_x = prefix_w;

    // Render optional Nerd Font icon + 1 trailing space if room permits.
    if let Some((glyph, icon_style)) = icon {
        let glyph_w = UnicodeWidthStr::width(glyph).max(1);
        let icon_total_w = glyph_w + 1;
        if cursor_x + icon_total_w + MIN_NAME_COLS <= width {
            buf.set_string(x + cursor_x as u16, y, glyph, icon_style);
            cursor_x += icon_total_w;
        }
    }

    let close_w = if show_close { 2 } else { 0 };
    let budget_for_name_and_badges = width.saturating_sub(cursor_x + close_w);

    // Select as many badges as fit while keeping at least MIN_NAME_COLS for the filename.
    let mut selected_badges: Vec<Badge> = Vec::new();
    let mut badges_w: usize = 0;
    for badge in prioritized_badges {
        let bw = UnicodeWidthStr::width(badge.text.as_str());
        // Each badge needs 1 leading space separator.
        let needed = bw + 1;
        if badges_w + needed + MIN_NAME_COLS <= budget_for_name_and_badges {
            badges_w += needed;
            selected_badges.push(badge);
        }
    }
    selected_badges.sort_by_key(|b| b.order);

    let avail_for_name = budget_for_name_and_badges.saturating_sub(badges_w);
    render_label(
        buf,
        x + cursor_x as u16,
        y,
        avail_for_name,
        label,
        parent_style,
        text_style,
    );

    // Render right-aligned badges before the close button.
    let mut badge_x = width.saturating_sub(close_w + badges_w);
    for badge in &selected_badges {
        badge_x += 1; // leading separator space
        buf.set_string(x + badge_x as u16, y, &badge.text, badge.style);
        badge_x += UnicodeWidthStr::width(badge.text.as_str());
    }

    if show_close && width >= 2 {
        let close_x = x + (width - 1) as u16;
        buf.set_string(close_x, y, "×", close_style);
    }
}

fn render_label(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_width: usize,
    label: &DisplayLabel,
    parent_style: Style,
    name_style: Style,
) {
    if max_width == 0 {
        return;
    }
    match &label.parent {
        None => {
            let truncated = truncate_to_width(&label.filename, max_width);
            buf.set_string(x, y, &truncated, name_style);
        }
        Some(parent) => {
            let full = format!("{}{}", parent, label.filename);
            let truncated = truncate_to_width(&full, max_width);
            if let Some(rest) = truncated.strip_prefix(parent.as_str()) {
                let parent_w = UnicodeWidthStr::width(parent.as_str()) as u16;
                buf.set_string(x, y, parent, parent_style);
                buf.set_string(x + parent_w, y, rest, name_style);
            } else {
                // Truncated inside the parent prefix itself.
                buf.set_string(x, y, &truncated, parent_style);
            }
        }
    }
}

/// Truncates `s` to fit within `max_width` display columns, appending `…` if truncated.
fn truncate_to_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if UnicodeWidthStr::width(s) <= max_width {
        return s.to_string();
    }
    if max_width == 1 {
        return "…".to_string();
    }

    let target = max_width - 1;
    let mut out = String::new();
    let mut current = 0;
    for ch in s.chars() {
        let w = UnicodeWidthChar::width(ch).unwrap_or(0);
        if current + w > target {
            break;
        }
        out.push(ch);
        current += w;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::*;
    use crate::config::{ColorConfig, SidebarConfig};
    use crate::sidebar::git::GitStatusSnapshot;
    use crate::sidebar::model::{BufferInfo, NvimSnapshot, TabSnapshot, WindowSnapshot};

    #[test]
    fn truncates_ascii_and_cjk_safely() {
        assert_eq!(truncate_to_width("main.rs", 10), "main.rs");
        assert_eq!(truncate_to_width("very_long_filename.rs", 8), "very_lo…");
        assert_eq!(truncate_to_width("日本語ファイル.rs", 7), "日本語…");
    }

    #[test]
    fn renders_icons_diagnostics_git_status_and_disambiguated_parent_path() {
        let mut sidebar =
            SidebarState::from_config(&SidebarConfig::default(), &crate::config::IconConfig::default());
        sidebar.model.apply_snapshot(NvimSnapshot {
            cwd: "/repo".into(),
            current_tab: 1,
            current_win: 10,
            current_buf: 1,
            tabs: vec![TabSnapshot {
                tab_id: 1,
                tab_nr: 1,
                active_win: 10,
                windows: vec![WindowSnapshot {
                    win_id: 10,
                    buf_id: 1,
                }],
            }],
            buffers: vec![
                BufferInfo {
                    buf_id: 1,
                    name: "/repo/src/ui/mod.rs".into(),
                    modified: true,
                    readonly: false,
                    filetype: "rust".into(),
                    buftype: String::new(),
                    listed: true,
                    diag_error: 2,
                    diag_warn: 1,
                },
                BufferInfo {
                    buf_id: 2,
                    name: "/repo/src/sidebar/mod.rs".into(),
                    modified: false,
                    readonly: false,
                    filetype: "rust".into(),
                    buftype: String::new(),
                    listed: true,
                    diag_error: 0,
                    diag_warn: 0,
                },
            ],
        });

        let mut statuses = HashMap::new();
        statuses.insert(PathBuf::from("/repo/src/ui/mod.rs"), GitFileStatus::Modified);
        statuses.insert(
            PathBuf::from("/repo/src/sidebar/mod.rs"),
            GitFileStatus::Untracked,
        );
        sidebar.apply_git_status(GitStatusSnapshot {
            repo_root: Some(PathBuf::from("/repo")),
            statuses,
        });

        let theme = ColorConfig::default().to_theme();
        let area = Rect::new(0, 0, 34, 4);
        let mut buf = Buffer::empty(area);
        SidebarView::new(&sidebar, &theme, false, None).render(area, &mut buf);

        let row_text = |y: u16| -> String {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect()
        };

        let row1 = row_text(1);
        let row2 = row_text(2);
        assert!(row1.contains("\u{e68b}"), "expected Rust icon in: {row1}");
        assert!(row1.contains("ui/mod.rs"), "expected parent/name in: {row1}");
        assert!(row1.contains("E2"), "expected diag_error in: {row1}");
        assert!(row1.contains("W1"), "expected diag_warn in: {row1}");
        assert!(row1.contains(" M "), "expected git modified in: {row1}");
        assert!(row1.contains("●"), "expected modified dot in: {row1}");
        assert!(row1.ends_with('×'), "expected close button in: {row1}");

        assert!(
            row2.contains("sidebar/mod.rs"),
            "expected parent/name in: {row2}"
        );
        assert!(row2.contains(" ? "), "expected git untracked in: {row2}");
    }
}
