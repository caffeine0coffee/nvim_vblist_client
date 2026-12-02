-- Injected by nvim_vblist_client at startup via nvim_exec_lua.
-- Arg 1: RPC channel ID of the client.
local chan = ...
if type(chan) ~= "number" or chan <= 0 then
  return
end

local uv = vim.uv or vim.loop
local state_timer = uv.new_timer()
local DEBOUNCE_MS = 20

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

local augroup = vim.api.nvim_create_augroup("NvimVblistClientBridge", { clear = true })

vim.api.nvim_create_autocmd({
  "BufAdd",
  "BufDelete",
  "BufWipeout",
  "BufEnter",
  "BufModifiedSet",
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

vim.api.nvim_create_autocmd({
  "BufWritePost",
  "FocusGained",
  "DirChanged",
}, {
  group = augroup,
  callback = emit_git_refresh,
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

-- Expose immediate state refresh for client-initiated operations (e.g. :tabmove).
_G.__nvim_vblist_emit_state = emit_state

-- Push initial state immediately upon injection.
emit_state()
