use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::Widget;

use crate::nvim::grid::{DefaultColors, GridState, HlAttr};

/// Renders the Neovim `ext_linegrid` state directly into a ratatui `Buffer`.
pub struct NvimView<'a> {
    grid: &'a GridState,
}

impl<'a> NvimView<'a> {
    pub fn new(grid: &'a GridState) -> Self {
        Self { grid }
    }
}

impl Widget for NvimView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let max_rows = (area.height as usize).min(self.grid.height);
        let max_cols = (area.width as usize).min(self.grid.width);

        for row in 0..max_rows {
            let y = area.y + row as u16;
            for col in 0..max_cols {
                let Some(cell) = self.grid.cell(row, col) else {
                    continue;
                };

                let x = area.x + col as u16;

                // Mark the trailing continuation cell of a double-width (CJK) character
                // as skipped so ratatui's diff renderer neither emits a stray cell nor
                // leaves stale characters from a previous frame.
                if cell.is_continuation {
                    if let Some(buf_cell) = buf.cell_mut((x, y)) {
                        buf_cell.set_skip(true);
                    }
                    continue;
                }

                let style = resolve_style(
                    cell.hl_id,
                    &self.grid.hl_attrs,
                    self.grid.default_colors,
                );

                let symbol = if cell.text.is_empty() {
                    " "
                } else {
                    cell.text.as_str()
                };

                if let Some(buf_cell) = buf.cell_mut((x, y)) {
                    buf_cell.set_symbol(symbol);
                    buf_cell.set_style(style);
                }
            }
        }
    }
}

fn rgb_to_color(rgb: u32) -> Color {
    let r = ((rgb >> 16) & 0xFF) as u8;
    let g = ((rgb >> 8) & 0xFF) as u8;
    let b = (rgb & 0xFF) as u8;
    Color::Rgb(r, g, b)
}

fn resolve_style(
    hl_id: u64,
    hl_attrs: &std::collections::HashMap<u64, HlAttr>,
    defaults: DefaultColors,
) -> Style {
    let Some(attr) = hl_attrs.get(&hl_id) else {
        return Style::default()
            .fg(rgb_to_color(defaults.fg))
            .bg(rgb_to_color(defaults.bg));
    };

    let mut fg = attr.foreground.unwrap_or(defaults.fg);
    let mut bg = attr.background.unwrap_or(defaults.bg);
    if attr.reverse {
        std::mem::swap(&mut fg, &mut bg);
    }

    let mut style = Style::default()
        .fg(rgb_to_color(fg))
        .bg(rgb_to_color(bg));

    let mut modifiers = Modifier::empty();
    if attr.bold {
        modifiers |= Modifier::BOLD;
    }
    if attr.italic {
        modifiers |= Modifier::ITALIC;
    }
    if attr.underline || attr.undercurl || attr.underdouble || attr.underdotted || attr.underdashed {
        modifiers |= Modifier::UNDERLINED;
    }
    if attr.strikethrough {
        modifiers |= Modifier::CROSSED_OUT;
    }

    if !modifiers.is_empty() {
        style = style.add_modifier(modifiers);
    }

    style
}
