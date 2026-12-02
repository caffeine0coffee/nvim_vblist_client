pub mod nvim_view;

use std::io::Write;

use anyhow::Result;
use crossterm::cursor::SetCursorStyle;
use crossterm::queue;
use ratatui::Frame;

use crate::nvim::grid::{CursorShape, GridState};
use self::nvim_view::NvimView;

/// Renders the entire TUI frame.
/// In Phase 1, the Neovim grid occupies the full terminal area.
pub fn render(frame: &mut Frame, grid: &GridState) {
    let area = frame.area();
    frame.render_widget(NvimView::new(grid), area);

    if !grid.busy && area.width > 0 && area.height > 0 {
        let cx = area.x + (grid.cursor_col as u16).min(area.width.saturating_sub(1));
        let cy = area.y + (grid.cursor_row as u16).min(area.height.saturating_sub(1));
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
