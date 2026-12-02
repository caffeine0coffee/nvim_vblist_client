use std::collections::HashMap;

use rmpv::Value;

/// A single cell in the Neovim `ext_linegrid` buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridCell {
    /// UTF-8 text of the cell (typically 1 grapheme cluster, or empty for CJK continuation cells).
    pub text: String,
    /// Highlight attribute ID referencing `GridState::hl_attrs`.
    pub hl_id: u64,
    /// True if this cell is the right half of a double-width character (sent as `""` by Neovim).
    pub is_continuation: bool,
}

impl Default for GridCell {
    fn default() -> Self {
        Self {
            text: " ".to_string(),
            hl_id: 0,
            is_continuation: false,
        }
    }
}

/// RGB highlight attributes defined by `hl_attr_define`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HlAttr {
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub special: Option<u32>,
    pub reverse: bool,
    pub italic: bool,
    pub bold: bool,
    pub strikethrough: bool,
    pub underline: bool,
    pub undercurl: bool,
    pub underdouble: bool,
    pub underdotted: bool,
    pub underdashed: bool,
}

/// Default RGB colors set by `default_colors_set`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultColors {
    pub fg: u32,
    pub bg: u32,
    pub sp: u32,
}

impl Default for DefaultColors {
    fn default() -> Self {
        Self {
            fg: 0x00FF_FFFF,
            bg: 0x0000_0000,
            sp: 0x00FF_0000,
        }
    }
}

/// Cursor shape reported by `mode_info_set`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Block,
    Horizontal,
    Vertical,
}

/// Cursor style info for a single Neovim mode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModeInfo {
    pub name: String,
    pub cursor_shape: CursorShape,
    pub blink: bool,
}

/// Manages the main Neovim UI grid (`ext_linegrid`), highlight table, and cursor state.
#[derive(Debug)]
pub struct GridState {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<GridCell>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub default_colors: DefaultColors,
    pub hl_attrs: HashMap<u64, HlAttr>,
    pub mode_info_enabled: bool,
    pub mode_infos: Vec<ModeInfo>,
    pub current_mode_idx: usize,
    pub busy: bool,
}

impl GridState {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![GridCell::default(); width * height],
            cursor_row: 0,
            cursor_col: 0,
            default_colors: DefaultColors::default(),
            hl_attrs: HashMap::new(),
            mode_info_enabled: false,
            mode_infos: Vec::new(),
            current_mode_idx: 0,
            busy: false,
        }
    }

    /// Returns the cell at `(row, col)` if within bounds.
    pub fn cell(&self, row: usize, col: usize) -> Option<&GridCell> {
        if row < self.height && col < self.width {
            self.cells.get(row * self.width + col)
        } else {
            None
        }
    }

    /// Returns the active `ModeInfo` if `mode_info_set` has enabled cursor styles.
    pub fn current_mode_info(&self) -> Option<&ModeInfo> {
        if !self.mode_info_enabled {
            return None;
        }
        self.mode_infos.get(self.current_mode_idx)
    }

    /// Applies a `redraw` notification payload (list of event batches).
    /// Returns `true` if a `flush` event was encountered and the UI should re-render.
    pub fn handle_redraw(&mut self, events: &[Value]) -> bool {
        let mut should_flush = false;

        for event in events {
            let Some(arr) = event.as_array() else {
                continue;
            };
            let Some(name) = arr.first().and_then(Value::as_str) else {
                continue;
            };

            for args in &arr[1..] {
                let Some(tuple) = args.as_array() else {
                    continue;
                };
                match name {
                    "grid_resize" => self.on_grid_resize(tuple),
                    "grid_clear" => self.on_grid_clear(tuple),
                    "grid_line" => self.on_grid_line(tuple),
                    "grid_scroll" => self.on_grid_scroll(tuple),
                    "grid_cursor_goto" => self.on_grid_cursor_goto(tuple),
                    "hl_attr_define" => self.on_hl_attr_define(tuple),
                    "default_colors_set" => self.on_default_colors_set(tuple),
                    "mode_info_set" => self.on_mode_info_set(tuple),
                    "mode_change" => self.on_mode_change(tuple),
                    "busy_start" => self.busy = true,
                    "busy_stop" => self.busy = false,
                    "flush" => should_flush = true,
                    _ => {}
                }
            }
        }

        should_flush
    }

    fn on_grid_resize(&mut self, args: &[Value]) {
        // [grid, width, height]
        if args.len() < 3 {
            return;
        }
        let width = args[1].as_u64().unwrap_or(0) as usize;
        let height = args[2].as_u64().unwrap_or(0) as usize;
        self.width = width;
        self.height = height;
        self.cells = vec![GridCell::default(); width * height];
        self.cursor_row = self.cursor_row.min(height.saturating_sub(1));
        self.cursor_col = self.cursor_col.min(width.saturating_sub(1));
    }

    fn on_grid_clear(&mut self, _args: &[Value]) {
        for cell in &mut self.cells {
            *cell = GridCell::default();
        }
    }

    fn on_grid_line(&mut self, args: &[Value]) {
        // [grid, row, col_start, cells, wrap]
        if args.len() < 4 {
            return;
        }
        let row = args[1].as_u64().unwrap_or(0) as usize;
        let mut col = args[2].as_u64().unwrap_or(0) as usize;
        let Some(cells_arr) = args[3].as_array() else {
            return;
        };

        if row >= self.height {
            return;
        }

        let mut current_hl_id: u64 = 0;

        for cell_spec in cells_arr {
            let Some(spec) = cell_spec.as_array() else {
                continue;
            };
            if spec.is_empty() {
                continue;
            }
            let text = spec[0].as_str().unwrap_or_default();
            if spec.len() >= 2
                && let Some(hl) = spec[1].as_u64()
            {
                current_hl_id = hl;
            }
            let repeat = if spec.len() >= 3 {
                spec[2].as_u64().unwrap_or(1) as usize
            } else {
                1
            };

            let is_continuation = text.is_empty();

            for _ in 0..repeat {
                if col >= self.width {
                    break;
                }
                let idx = row * self.width + col;
                self.cells[idx] = GridCell {
                    text: if is_continuation {
                        String::new()
                    } else {
                        text.to_string()
                    },
                    hl_id: current_hl_id,
                    is_continuation,
                };
                col += 1;
            }
        }
    }

    fn on_grid_scroll(&mut self, args: &[Value]) {
        // [grid, top, bot, left, right, rows, cols]
        if args.len() < 7 {
            return;
        }
        let top = args[1].as_u64().unwrap_or(0) as usize;
        let bot = (args[2].as_u64().unwrap_or(0) as usize).min(self.height);
        let left = args[3].as_u64().unwrap_or(0) as usize;
        let right = (args[4].as_u64().unwrap_or(0) as usize).min(self.width);
        let rows = args[5].as_i64().unwrap_or(0);

        if top >= bot || left >= right || rows == 0 {
            return;
        }

        if rows > 0 {
            let shift = rows as usize;
            for dst_row in top..bot {
                let src_row = dst_row + shift;
                if src_row < bot {
                    for col in left..right {
                        let dst_idx = dst_row * self.width + col;
                        let src_idx = src_row * self.width + col;
                        self.cells[dst_idx] = self.cells[src_idx].clone();
                    }
                } else {
                    for col in left..right {
                        self.cells[dst_row * self.width + col] = GridCell::default();
                    }
                }
            }
        } else {
            let shift = (-rows) as usize;
            for dst_row in (top..bot).rev() {
                if dst_row >= top + shift {
                    let src_row = dst_row - shift;
                    for col in left..right {
                        let dst_idx = dst_row * self.width + col;
                        let src_idx = src_row * self.width + col;
                        self.cells[dst_idx] = self.cells[src_idx].clone();
                    }
                } else {
                    for col in left..right {
                        self.cells[dst_row * self.width + col] = GridCell::default();
                    }
                }
            }
        }
    }

    fn on_grid_cursor_goto(&mut self, args: &[Value]) {
        // [grid, row, col]
        if args.len() < 3 {
            return;
        }
        self.cursor_row = args[1].as_u64().unwrap_or(0) as usize;
        self.cursor_col = args[2].as_u64().unwrap_or(0) as usize;
    }

    fn on_hl_attr_define(&mut self, args: &[Value]) {
        // [id, rgb_attrs, cterm_attrs, info]
        if args.len() < 2 {
            return;
        }
        let Some(id) = args[0].as_u64() else {
            return;
        };
        let mut attr = HlAttr::default();
        if let Some(map) = args[1].as_map() {
            for (k, v) in map {
                let Some(key) = k.as_str() else {
                    continue;
                };
                match key {
                    "foreground" => attr.foreground = v.as_u64().map(|c| c as u32),
                    "background" => attr.background = v.as_u64().map(|c| c as u32),
                    "special" => attr.special = v.as_u64().map(|c| c as u32),
                    "reverse" => attr.reverse = v.as_bool().unwrap_or(false),
                    "italic" => attr.italic = v.as_bool().unwrap_or(false),
                    "bold" => attr.bold = v.as_bool().unwrap_or(false),
                    "strikethrough" => attr.strikethrough = v.as_bool().unwrap_or(false),
                    "underline" => attr.underline = v.as_bool().unwrap_or(false),
                    "undercurl" => attr.undercurl = v.as_bool().unwrap_or(false),
                    "underdouble" => attr.underdouble = v.as_bool().unwrap_or(false),
                    "underdotted" => attr.underdotted = v.as_bool().unwrap_or(false),
                    "underdashed" => attr.underdashed = v.as_bool().unwrap_or(false),
                    _ => {}
                }
            }
        }
        self.hl_attrs.insert(id, attr);
    }

    fn on_default_colors_set(&mut self, args: &[Value]) {
        // [rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg]
        if args.len() < 3 {
            return;
        }
        if let Some(fg) = args[0].as_i64()
            && fg >= 0
        {
            self.default_colors.fg = fg as u32;
        }
        if let Some(bg) = args[1].as_i64()
            && bg >= 0
        {
            self.default_colors.bg = bg as u32;
        }
        if let Some(sp) = args[2].as_i64()
            && sp >= 0
        {
            self.default_colors.sp = sp as u32;
        }
    }

    fn on_mode_info_set(&mut self, args: &[Value]) {
        // [enabled, cursor_styles]
        if args.len() < 2 {
            return;
        }
        self.mode_info_enabled = args[0].as_bool().unwrap_or(false);
        self.mode_infos.clear();

        if let Some(styles) = args[1].as_array() {
            for style in styles {
                let mut info = ModeInfo::default();
                if let Some(map) = style.as_map() {
                    for (k, v) in map {
                        let Some(key) = k.as_str() else {
                            continue;
                        };
                        match key {
                            "name" => info.name = v.as_str().unwrap_or_default().to_string(),
                            "cursor_shape" => {
                                info.cursor_shape = match v.as_str().unwrap_or("block") {
                                    "horizontal" => CursorShape::Horizontal,
                                    "vertical" => CursorShape::Vertical,
                                    _ => CursorShape::Block,
                                };
                            }
                            "blinkon" if v.as_u64().unwrap_or(0) > 0 => {
                                info.blink = true;
                            }
                            _ => {}
                        }
                    }
                }
                self.mode_infos.push(info);
            }
        }
    }

    fn on_mode_change(&mut self, args: &[Value]) {
        // [mode, mode_idx]
        if args.len() < 2 {
            return;
        }
        self.current_mode_idx = args[1].as_u64().unwrap_or(0) as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_line_handles_hl_inheritance_repeat_and_cjk_continuation() {
        let mut grid = GridState::new(6, 2);

        // ["grid_line", [1, 0, 0, [["あ", 5], [""], ["x", 2, 3]], false]]
        let event = Value::Array(vec![
            Value::from("grid_line"),
            Value::Array(vec![
                Value::from(1u64),
                Value::from(0u64),
                Value::from(0u64),
                Value::Array(vec![
                    Value::Array(vec![Value::from("あ"), Value::from(5u64)]),
                    Value::Array(vec![Value::from("")]),
                    Value::Array(vec![Value::from("x"), Value::from(2u64), Value::from(3u64)]),
                ]),
                Value::from(false),
            ]),
        ]);

        assert!(!grid.handle_redraw(&[event]));

        let c0 = grid.cell(0, 0).unwrap();
        assert_eq!(c0.text, "あ");
        assert_eq!(c0.hl_id, 5);
        assert!(!c0.is_continuation);

        let c1 = grid.cell(0, 1).unwrap();
        assert_eq!(c1.text, "");
        assert_eq!(c1.hl_id, 5);
        assert!(c1.is_continuation);

        for col in 2..5 {
            let c = grid.cell(0, col).unwrap();
            assert_eq!(c.text, "x");
            assert_eq!(c.hl_id, 2);
            assert!(!c.is_continuation);
        }
    }

    #[test]
    fn grid_scroll_up_and_down() {
        let mut grid = GridState::new(3, 4);
        for row in 0..4 {
            let ch = format!("{}", row);
            grid.cells[row * 3].text = ch;
        }

        // Scroll up by 1 row in [0..4, 0..3]
        let up = Value::Array(vec![
            Value::from("grid_scroll"),
            Value::Array(vec![
                Value::from(1u64),
                Value::from(0u64),
                Value::from(4u64),
                Value::from(0u64),
                Value::from(3u64),
                Value::from(1i64),
                Value::from(0i64),
            ]),
        ]);
        grid.handle_redraw(&[up]);
        assert_eq!(grid.cell(0, 0).unwrap().text, "1");
        assert_eq!(grid.cell(1, 0).unwrap().text, "2");
        assert_eq!(grid.cell(2, 0).unwrap().text, "3");
        assert_eq!(grid.cell(3, 0).unwrap().text, " ");

        // Scroll down by 1 row in [0..4, 0..3]
        let down = Value::Array(vec![
            Value::from("grid_scroll"),
            Value::Array(vec![
                Value::from(1u64),
                Value::from(0u64),
                Value::from(4u64),
                Value::from(0u64),
                Value::from(3u64),
                Value::from(-1i64),
                Value::from(0i64),
            ]),
        ]);
        grid.handle_redraw(&[down]);
        assert_eq!(grid.cell(0, 0).unwrap().text, " ");
        assert_eq!(grid.cell(1, 0).unwrap().text, "1");
        assert_eq!(grid.cell(2, 0).unwrap().text, "2");
        assert_eq!(grid.cell(3, 0).unwrap().text, "3");
    }
}
