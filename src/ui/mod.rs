pub mod nvim_view;
pub mod sidebar_view;

use std::io::Write;

use anyhow::Result;
use crossterm::cursor::SetCursorStyle;
use crossterm::queue;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::config::ThemeColors;
use crate::input::Focus;
use crate::input::mouse::SidebarDragPreview;
use crate::nvim::grid::{CursorShape, GridState};
use crate::sidebar::SidebarState;
use self::nvim_view::NvimView;
use self::sidebar_view::SidebarView;

/// Renders the entire TUI frame:
/// `[ Left: Sidebar | 1-col Border | Right: Neovim Grid ]` when visible,
/// or full-width Neovim Grid when hidden.
pub fn render(
    frame: &mut Frame,
    grid: &GridState,
    sidebar: &SidebarState,
    focus: Focus,
    drag_preview: Option<SidebarDragPreview>,
    theme: &ThemeColors,
) {
    let area = frame.area();
    let eff_sidebar_w = sidebar.effective_width(area.width);
    let sidebar_focused = focus == Focus::Sidebar;

    let nvim_area = if eff_sidebar_w > 0 && area.width > eff_sidebar_w + 1 {
        let sidebar_area = Rect::new(area.x, area.y, eff_sidebar_w, area.height);
        let border_x = area.x + eff_sidebar_w;
        let nvim_x = border_x + 1;
        let nvim_w = area.width - eff_sidebar_w - 1;

        frame.render_widget(
            SidebarView::new(sidebar, theme, sidebar_focused, drag_preview),
            sidebar_area,
        );

        // Draw 1-column vertical divider between sidebar and Neovim grid.
        let border_fg = if sidebar_focused {
            theme.tab_header_fg
        } else {
            theme.border
        };
        let border_style = Style::default().fg(border_fg).bg(theme.background);
        let buf = frame.buffer_mut();
        for y in area.y..area.y + area.height {
            if let Some(cell) = buf.cell_mut((border_x, y)) {
                cell.set_symbol("│");
                cell.set_style(border_style);
            }
        }

        Rect::new(nvim_x, area.y, nvim_w, area.height)
    } else {
        area
    };

    frame.render_widget(NvimView::new(grid), nvim_area);

    if focus == Focus::Neovim && !grid.busy && nvim_area.width > 0 && nvim_area.height > 0 {
        let cx = nvim_area.x + (grid.cursor_col as u16).min(nvim_area.width.saturating_sub(1));
        let cy = nvim_area.y + (grid.cursor_row as u16).min(nvim_area.height.saturating_sub(1));
        frame.set_cursor_position((cx, cy));
    }
}

/// Comparable representation of the active terminal cursor style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStyleState {
    Default,
    Block { blink: bool },
    Horizontal { blink: bool },
    Vertical { blink: bool },
}

impl CursorStyleState {
    fn to_crossterm(self) -> SetCursorStyle {
        match self {
            Self::Default => SetCursorStyle::DefaultUserShape,
            Self::Block { blink: true } => SetCursorStyle::BlinkingBlock,
            Self::Block { blink: false } => SetCursorStyle::SteadyBlock,
            Self::Horizontal { blink: true } => SetCursorStyle::BlinkingUnderScore,
            Self::Horizontal { blink: false } => SetCursorStyle::SteadyUnderScore,
            Self::Vertical { blink: true } => SetCursorStyle::BlinkingBar,
            Self::Vertical { blink: false } => SetCursorStyle::SteadyBar,
        }
    }
}

/// Converts a Neovim `CursorShape` + blink flag into a comparable `CursorStyleState`.
pub fn cursor_style_for_grid(grid: &GridState) -> CursorStyleState {
    match grid.current_mode_info() {
        Some(info) => match info.cursor_shape {
            CursorShape::Block => CursorStyleState::Block { blink: info.blink },
            CursorShape::Horizontal => CursorStyleState::Horizontal { blink: info.blink },
            CursorShape::Vertical => CursorStyleState::Vertical { blink: info.blink },
        },
        None => CursorStyleState::Default,
    }
}

/// Applies the cursor shape escape sequence if it changed since the last frame.
pub fn sync_cursor_style<W: Write>(
    writer: &mut W,
    grid: &GridState,
    last_style: &mut Option<CursorStyleState>,
) -> Result<()> {
    let desired = cursor_style_for_grid(grid);
    if *last_style != Some(desired) {
        queue!(writer, desired.to_crossterm())?;
        writer.flush()?;
        *last_style = Some(desired);
    }
    Ok(())
}
