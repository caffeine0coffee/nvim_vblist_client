use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::Widget;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::config::ThemeColors;
use crate::sidebar::SidebarState;
use crate::sidebar::model::SidebarItem;

/// Renders the vertical buffer list sidebar (Tabpage -> Window tree + Hidden Buffers).
pub struct SidebarView<'a> {
    sidebar: &'a SidebarState,
    theme: &'a ThemeColors,
}

impl<'a> SidebarView<'a> {
    pub fn new(sidebar: &'a SidebarState, theme: &'a ThemeColors) -> Self {
        Self { sidebar, theme }
    }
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
        let start = self.sidebar.scroll_offset.min(items.len());
        let width = area.width as usize;

        for (row_offset, item) in items[start..].iter().take(area.height as usize).enumerate() {
            let y = area.y + row_offset as u16;
            match item {
                SidebarItem::TabHeader {
                    tab_nr, is_current, ..
                } => {
                    let fg = if *is_current {
                        self.theme.tab_header_fg
                    } else {
                        self.theme.inactive_fg
                    };
                    let style = Style::default()
                        .fg(fg)
                        .bg(self.theme.background)
                        .add_modifier(Modifier::BOLD);
                    let label = format!(" ▼ Tab {}", tab_nr);
                    let truncated = truncate_to_width(&label, width);
                    buf.set_string(area.x, y, &truncated, style);
                }

                SidebarItem::WindowEntry {
                    buf_id,
                    is_current_win,
                    is_active_in_tab,
                    ..
                } => {
                    let bg = if *is_current_win {
                        self.theme.active_bg
                    } else {
                        self.theme.background
                    };
                    let fg = if *is_current_win || *is_active_in_tab {
                        self.theme.active_fg
                    } else {
                        self.theme.inactive_fg
                    };
                    let mut style = Style::default().fg(fg).bg(bg);
                    if *is_current_win {
                        style = style.add_modifier(Modifier::BOLD);
                    }

                    // Fill row background when highlighted.
                    if *is_current_win {
                        for x in area.x..area.x + area.width {
                            if let Some(cell) = buf.cell_mut((x, y)) {
                                cell.set_style(style);
                            }
                        }
                    }

                    let prefix = if *is_current_win { " ▸ " } else { "   " };
                    let (name, modified) = match self.sidebar.model.buffer(*buf_id) {
                        Some(b) => (b.display_name(), b.modified),
                        None => (format!("[Buf {}]", buf_id), false),
                    };

                    render_buffer_row(
                        buf,
                        area.x,
                        y,
                        width,
                        prefix,
                        &name,
                        modified,
                        style,
                        Style::default().fg(self.theme.modified_fg).bg(bg),
                    );
                }

                SidebarItem::HiddenHeader { count } => {
                    let style = Style::default()
                        .fg(self.theme.border)
                        .bg(self.theme.background)
                        .add_modifier(Modifier::BOLD);
                    let label = format!(" ── Hidden ({})", count);
                    let truncated = truncate_to_width(&label, width);
                    buf.set_string(area.x, y, &truncated, style);
                }

                SidebarItem::HiddenBufferEntry { buf_id } => {
                    let style = Style::default()
                        .fg(self.theme.inactive_fg)
                        .bg(self.theme.background);
                    let (name, modified) = match self.sidebar.model.buffer(*buf_id) {
                        Some(b) => (b.display_name(), b.modified),
                        None => (format!("[Buf {}]", buf_id), false),
                    };

                    render_buffer_row(
                        buf,
                        area.x,
                        y,
                        width,
                        "   ",
                        &name,
                        modified,
                        style,
                        Style::default()
                            .fg(self.theme.modified_fg)
                            .bg(self.theme.background),
                    );
                }
            }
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
    name: &str,
    modified: bool,
    text_style: Style,
    mod_style: Style,
) {
    let prefix_w = UnicodeWidthStr::width(prefix);
    let mod_suffix = if modified { " ●" } else { "" };
    let mod_w = if modified { 2 } else { 0 };

    if width <= prefix_w {
        let p = truncate_to_width(prefix, width);
        buf.set_string(x, y, &p, text_style);
        return;
    }

    buf.set_string(x, y, prefix, text_style);

    let avail_for_name = width.saturating_sub(prefix_w + mod_w);
    let truncated_name = truncate_to_width(name, avail_for_name);
    let name_w = UnicodeWidthStr::width(truncated_name.as_str());
    buf.set_string(x + prefix_w as u16, y, &truncated_name, text_style);

    if modified && prefix_w + name_w + mod_w <= width {
        let mod_x = x + (width - mod_w) as u16;
        buf.set_string(mod_x, y, mod_suffix, mod_style);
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
    use super::*;

    #[test]
    fn truncates_ascii_and_cjk_safely() {
        assert_eq!(truncate_to_width("main.rs", 10), "main.rs");
        assert_eq!(truncate_to_width("very_long_filename.rs", 8), "very_lo…");
        assert_eq!(truncate_to_width("日本語ファイル.rs", 7), "日本語…");
    }
}
