-- Injected by nvim_vblist_client at startup via nvim_exec_lua.
-- Arg 1: RPC channel ID of the client.
local chan = ...
if type(chan) ~= "number" or chan <= 0 then
  return
end

local uv = vim.uv or vim.loop
local state_timer = uv.new_timer()
local color_timer = uv.new_timer()
local DEBOUNCE_MS = 20
local COLOR_DEBOUNCE_MS = 30

local IGNORED_FILETYPES = {
  ["neo-tree"] = true,
  ["NvimTree"] = true,
  ["oil"] = true,
  ["qf"] = true,
  ["help"] = true,
  ["TelescopePrompt"] = true,
  ["TelescopeResults"] = true,
  ["Trouble"] = true,
  ["trouble"] = true,
  ["aerial"] = true,
  ["undotree"] = true,
  ["Outline"] = true,
  ["alpha"] = true,
  ["dashboard"] = true,
  ["starter"] = true,
  ["lazy"] = true,
  ["mason"] = true,
  ["noice"] = true,
  ["notify"] = true,
  ["toggleterm"] = true,
}

local function is_normal_window(win)
  local ok, cfg = pcall(vim.api.nvim_win_get_config, win)
  if not ok or type(cfg) ~= "table" then
    return false
  end
  return (cfg.relative or "") == ""
end

local function is_user_buffer(buf)
  if not vim.api.nvim_buf_is_valid(buf) then
    return false
  end
  if not vim.bo[buf].buflisted then
    return false
  end
  if (vim.bo[buf].buftype or "") ~= "" then
    return false
  end
  local ft = vim.bo[buf].filetype or ""
  if IGNORED_FILETYPES[ft] then
    return false
  end
  return true
end

local function collect_state()
  local current_tab = vim.api.nvim_get_current_tabpage()
  local current_win = vim.api.nvim_get_current_win()
  local current_buf = vim.api.nvim_get_current_buf()

  local tabs = {}

  for _, tab in ipairs(vim.api.nvim_list_tabpages()) do
    local tab_nr = vim.api.nvim_tabpage_get_number(tab)
    local active_win = vim.api.nvim_tabpage_get_win(tab)
    local windows = {}

    for _, win in ipairs(vim.api.nvim_tabpage_list_wins(tab)) do
      if is_normal_window(win) then
        local buf = vim.api.nvim_win_get_buf(win)
        if is_user_buffer(buf) then
          table.insert(windows, {
            win_id = win,
            buf_id = buf,
          })
        end
      end
    end

    table.insert(tabs, {
      tab_id = tab,
      tab_nr = tab_nr,
      active_win = active_win,
      windows = windows,
    })
  end

  local buffers = {}
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if is_user_buffer(buf) then
      local diag_error = 0
      local diag_warn = 0
      if vim.diagnostic and vim.diagnostic.get then
        diag_error = #vim.diagnostic.get(buf, { severity = vim.diagnostic.severity.ERROR })
        diag_warn = #vim.diagnostic.get(buf, { severity = vim.diagnostic.severity.WARN })
      end
      table.insert(buffers, {
        buf_id = buf,
        name = vim.api.nvim_buf_get_name(buf),
        modified = vim.bo[buf].modified,
        readonly = vim.bo[buf].readonly,
        filetype = vim.bo[buf].filetype or "",
        buftype = vim.bo[buf].buftype or "",
        listed = true,
        diag_error = diag_error,
        diag_warn = diag_warn,
      })
    end
  end

  return {
    cwd = vim.fn.getcwd(),
    current_tab = current_tab,
    current_win = current_win,
    current_buf = current_buf,
    tabs = tabs,
    buffers = buffers,
  }
end

local function emit_state()
  local ok, payload = pcall(collect_state)
  if ok and payload then
    pcall(vim.rpcnotify, chan, "sidebar:state", payload)
  end
end

local function schedule_state()
  if not state_timer then
    emit_state()
    return
  end
  state_timer:stop()
  state_timer:start(DEBOUNCE_MS, 0, vim.schedule_wrap(emit_state))
end

local function emit_git_refresh()
  pcall(vim.rpcnotify, chan, "sidebar:git_refresh", vim.fn.getcwd())
end

local function colors_equal(a, b)
  if type(a) ~= "table" or type(b) ~= "table" then
    return false
  end
  return a.kind == b.kind and a.value == b.value
end

local function get_hl_color(group, attr, use_gui)
  if not vim.api.nvim_get_hl then
    return nil
  end
  local ok, hl = pcall(vim.api.nvim_get_hl, 0, { name = group, link = false })
  if not ok or type(hl) ~= "table" then
    return nil
  end
  local target = attr
  if hl.reverse then
    target = (attr == "fg" and "bg" or "fg")
  end
  if use_gui then
    local val = hl[target]
    if type(val) == "number" then
      return { kind = "rgb", value = val }
    end
  else
    local key = (target == "fg") and "ctermfg" or "ctermbg"
    local val = hl[key]
    if type(val) == "number" then
      return { kind = "indexed", value = val }
    end
  end
  return nil
end

local function first_color(candidates, use_gui, avoid)
  local fallback = nil
  for _, cand in ipairs(candidates) do
    local col = get_hl_color(cand[1], cand[2], use_gui)
    if col then
      if cand[3] or not avoid or not colors_equal(col, avoid) then
        return col
      end
      if not fallback then
        fallback = col
      end
    end
  end
  return fallback
end

local function collect_colors()
  local use_gui = vim.o.termguicolors == true

  local background = first_color({
    { "NvimVblistBackground", "bg", true },
    { "NormalSB", "bg" },
    { "NormalFloat", "bg" },
    { "Normal", "bg" },
  }, use_gui)
  if not background then
    background = { kind = "reset" }
  end

  local avoid_bg = (background.kind ~= "reset") and background or nil

  return {
    background = background,
    border = first_color({
      { "NvimVblistBorder", "fg", true },
      { "WinSeparator", "fg" },
      { "VertSplit", "fg" },
      { "FloatBorder", "fg" },
      { "Comment", "fg" },
    }, use_gui),
    tab_header_fg = first_color({
      { "NvimVblistTabHeader", "fg", true },
      { "Title", "fg" },
      { "Directory", "fg" },
      { "TabLineSel", "fg" },
      { "Normal", "fg" },
    }, use_gui),
    active_bg = first_color({
      { "NvimVblistActive", "bg", true },
      { "CursorLine", "bg" },
      { "Visual", "bg" },
      { "PmenuSel", "bg" },
      { "StatusLine", "bg" },
    }, use_gui, avoid_bg),
    active_fg = first_color({
      { "NvimVblistActive", "fg", true },
      { "Normal", "fg" },
      { "TabLineSel", "fg" },
    }, use_gui),
    inactive_fg = first_color({
      { "NvimVblistInactive", "fg", true },
      { "Comment", "fg" },
      { "NonText", "fg" },
      { "TabLine", "fg" },
    }, use_gui),
    modified_fg = first_color({
      { "NvimVblistModified", "fg", true },
      { "DiagnosticWarn", "fg" },
      { "Changed", "fg" },
      { "DiffChange", "fg" },
      { "WarningMsg", "fg" },
    }, use_gui),
    diag_error = first_color({
      { "NvimVblistDiagError", "fg", true },
      { "DiagnosticError", "fg" },
      { "ErrorMsg", "fg" },
    }, use_gui),
    diag_warn = first_color({
      { "NvimVblistDiagWarn", "fg", true },
      { "DiagnosticWarn", "fg" },
      { "WarningMsg", "fg" },
    }, use_gui),
    git_modified = first_color({
      { "NvimVblistGitModified", "fg", true },
      { "GitSignsChange", "fg" },
      { "Changed", "fg" },
      { "DiffChange", "fg" },
      { "DiagnosticWarn", "fg" },
    }, use_gui),
    git_added = first_color({
      { "NvimVblistGitAdded", "fg", true },
      { "GitSignsAdd", "fg" },
      { "Added", "fg" },
      { "DiffAdd", "fg" },
      { "String", "fg" },
    }, use_gui),
    git_untracked = first_color({
      { "NvimVblistGitUntracked", "fg", true },
      { "GitSignsUntracked", "fg" },
      { "DiagnosticInfo", "fg" },
      { "DiagnosticHint", "fg" },
      { "Special", "fg" },
    }, use_gui),
  }
end

local function emit_colors()
  local ok, payload = pcall(collect_colors)
  if ok and payload then
    pcall(vim.rpcnotify, chan, "sidebar:colors", payload)
  end
end

local function schedule_colors()
  if not color_timer then
    emit_colors()
    return
  end
  color_timer:stop()
  color_timer:start(COLOR_DEBOUNCE_MS, 0, vim.schedule_wrap(emit_colors))
end

local augroup = vim.api.nvim_create_augroup("NvimVblistClientBridge", { clear = true })

vim.api.nvim_create_autocmd({
  "BufAdd",
  "BufDelete",
  "BufWipeout",
  "BufEnter",
  "BufFilePost",
  "WinEnter",
  "WinNew",
  "WinClosed",
  "TabNew",
  "TabClosed",
  "TabEnter",
  "DiagnosticChanged",
}, {
  group = augroup,
  callback = schedule_state,
})

if vim.fn.exists("##BufModifiedSet") == 1 then
  vim.api.nvim_create_autocmd("BufModifiedSet", {
    group = augroup,
    callback = schedule_state,
  })
else
  vim.api.nvim_create_autocmd("OptionSet", {
    group = augroup,
    pattern = "modified",
    callback = schedule_state,
  })
end

vim.api.nvim_create_autocmd({
  "BufWritePost",
  "FocusGained",
  "DirChanged",
}, {
  group = augroup,
  callback = emit_git_refresh,
})

vim.api.nvim_create_autocmd({
  "ColorScheme",
  "UIEnter",
  "VimEnter",
}, {
  group = augroup,
  callback = schedule_colors,
})

vim.api.nvim_create_autocmd("OptionSet", {
  group = augroup,
  pattern = { "background", "termguicolors" },
  callback = schedule_colors,
})

local commands = {
  SidebarToggle = "toggle",
  SidebarFocus = "focus",
  SidebarFocusNvim = "focus_nvim",
  SidebarNext = "next",
  SidebarPrev = "prev",
  SidebarMoveUp = "move_up",
  SidebarMoveDown = "move_down",
}

for cmd_name, action in pairs(commands) do
  vim.api.nvim_create_user_command(cmd_name, function()
    pcall(vim.rpcnotify, chan, "sidebar:cmd", action)
  end, {})
end

-- Expose immediate refresh hooks for client-initiated operations (e.g. :tabmove).
_G.__nvim_vblist_emit_state = emit_state
_G.__nvim_vblist_emit_colors = emit_colors

-- Push initial state and colorscheme immediately upon injection.
emit_state()
emit_colors()
