-- Minimal native global statusline (zero third-party plugins).

local M = {}

local _cached_branch = nil
local _last_file_buf = nil
local _setup_done = false

local MODE_LABELS = {
  n = "NORMAL",
  no = "OP",
  nov = "OP",
  noV = "OP",
  ["no\22"] = "OP",
  niI = "NORMAL",
  niR = "NORMAL",
  niV = "NORMAL",
  nt = "NORMAL",
  v = "VISUAL",
  V = "V-LINE",
  ["\22"] = "V-BLOCK",
  s = "SELECT",
  S = "S-LINE",
  ["\19"] = "S-BLOCK",
  i = "INSERT",
  ic = "INSERT",
  ix = "INSERT",
  R = "REPLACE",
  Rc = "REPLACE",
  Rx = "REPLACE",
  Rv = "V-REPLACE",
  c = "COMMAND",
  cv = "EX",
  ce = "EX",
  r = "PROMPT",
  rm = "MORE",
  ["r?"] = "CONFIRM",
  ["!"] = "SHELL",
  t = "TERMINAL",
}

local function escape_statusline(text)
  return (text:gsub("%%", "%%%%"))
end

function M.refresh_branch()
  local ok, core = pcall(require, "nvim_core")
  if not ok or not core.git or not core.git.branch then
    _cached_branch = nil
    return
  end
  local branch = core.git.branch(vim.fn.getcwd())
  if type(branch) == "string" and branch ~= "" then
    _cached_branch = branch
  else
    _cached_branch = nil
  end
end

local function mode_label()
  local m = vim.api.nvim_get_mode().mode
  return MODE_LABELS[m] or m:upper()
end

local function active_win_buf()
  local win = vim.g.statusline_winid
  if not win or not vim.api.nvim_win_is_valid(win) then
    win = vim.api.nvim_get_current_win()
  end
  local buf = vim.api.nvim_win_get_buf(win)
  return win, buf
end

local function truncate_left(text, max_w)
  if max_w <= 1 then
    return "…"
  end
  local len = vim.fn.strchars(text)
  if vim.fn.strdisplaywidth(text) <= max_w then
    return text
  end
  local start = math.max(0, len - (max_w - 1))
  local tail = vim.fn.strcharpart(text, start, len - start)
  while start < len and vim.fn.strdisplaywidth("…" .. tail) > max_w do
    start = start + 1
    tail = vim.fn.strcharpart(text, start, len - start)
  end
  return "…" .. tail
end

local function file_part(buf, max_w)
  local name = vim.api.nvim_buf_get_name(buf)
  local label
  if name == "" then
    label = "[No Name]"
  else
    label = vim.fn.fnamemodify(name, ":~:.")
  end

  local flags = {}
  if vim.bo[buf].modified then
    table.insert(flags, "+")
  end
  if vim.bo[buf].readonly or not vim.bo[buf].modifiable then
    table.insert(flags, "RO")
  end

  local suffix = #flags > 0 and (" " .. table.concat(flags, " ")) or ""
  if max_w and max_w > 0 then
    local budget = max_w - vim.fn.strdisplaywidth(suffix)
    if vim.fn.strdisplaywidth(label) > budget then
      local shortened = vim.fn.pathshorten(label)
      if vim.fn.strdisplaywidth(shortened) <= budget then
        label = shortened
      else
        label = truncate_left(label, math.max(8, budget))
      end
    end
  end

  return escape_statusline(label) .. suffix
end

local function diagnostics_part(buf)
  local counts = vim.diagnostic.count(buf)
  local errs = counts[vim.diagnostic.severity.ERROR] or 0
  local warns = counts[vim.diagnostic.severity.WARN] or 0
  if errs == 0 and warns == 0 then
    return ""
  end

  local parts = {}
  if errs > 0 then
    table.insert(parts, "%#DiagnosticError#E:" .. tostring(errs))
  end
  if warns > 0 then
    table.insert(parts, "%#DiagnosticWarn#W:" .. tostring(warns))
  end
  return table.concat(parts, " ") .. "%#StatusLine#"
end

local function is_editor_win(w)
  if not vim.api.nvim_win_is_valid(w) then
    return false
  end
  local cfg = vim.api.nvim_win_get_config(w)
  if cfg and cfg.relative and cfg.relative ~= "" then
    return false
  end
  local b = vim.api.nvim_win_get_buf(w)
  local bo = vim.bo[b]
  return bo.buftype ~= "terminal" and bo.filetype ~= "nvim_core_tree"
end

local function find_editor_win_buf()
  if _last_file_buf and vim.api.nvim_buf_is_valid(_last_file_buf) then
    for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
      if vim.api.nvim_win_get_buf(w) == _last_file_buf and is_editor_win(w) then
        return w, _last_file_buf
      end
    end
  end
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if is_editor_win(w) then
      local b = vim.api.nvim_win_get_buf(w)
      _last_file_buf = b
      return w, b
    end
  end
  return nil, nil
end

local function resolve_display_buf(win, buf)
  if is_editor_win(win) then
    _last_file_buf = buf
    return win, buf, false
  end
  local ed_win, ed_buf = find_editor_win_buf()
  if ed_win and ed_buf then
    return ed_win, ed_buf, true
  end
  if _last_file_buf and vim.api.nvim_buf_is_valid(_last_file_buf) then
    return win, _last_file_buf, true
  end
  return win, buf, vim.bo[buf].buftype == "terminal"
end

local function cursor_part(win, buf)
  local row, col = 1, 0
  if win and vim.api.nvim_win_is_valid(win) then
    local pos = vim.api.nvim_win_get_cursor(win)
    row, col = pos[1], pos[2]
  end
  local total = math.max(1, vim.api.nvim_buf_line_count(buf))
  local pct = math.floor(row * 100 / total)
  return string.format("%d:%d  %d%%%% ", row, col + 1, pct)
end

local function tree_offset_width()
  local ok, core = pcall(require, "nvim_core")
  if not ok or not core.tree or not core.tree.width then
    return 0
  end
  local w = core.tree.width()
  return w > 0 and w or 0
end

local function tree_offset_prefix(tree_w)
  if tree_w <= 0 then
    return ""
  end
  return string.rep(" ", tree_w) .. "%#WinSeparator#│%#StatusLine#"
end

local function plain_width(s)
  -- Strip statusline highlight tags (%#...#) and unescape %% before measuring width.
  local stripped = s:gsub("%%#[^#]*#", ""):gsub("%%%%", "%%")
  return vim.fn.strdisplaywidth(stripped)
end

function M.render()
  local raw_win, raw_buf = active_win_buf()
  local win, buf, from_fallback = resolve_display_buf(raw_win, raw_buf)
  local ft = vim.bo[buf].filetype

  if ft == "nvim_core_tree" then
    local hl = raw_win == vim.api.nvim_get_current_win() and "%#StatusLine#" or "%#StatusLineNC#"
    return hl .. " [Tree] %="
  end

  local tree_w = tree_offset_width()
  local mode = from_fallback and "NORMAL" or mode_label()
  local left_head = { " " .. mode }
  if _cached_branch then
    table.insert(left_head, escape_statusline(_cached_branch))
  end

  local right = {}
  local diag = diagnostics_part(buf)
  if diag ~= "" then
    table.insert(right, diag)
  end
  if ft ~= "" then
    table.insert(right, escape_statusline(ft))
  end
  local cursor_text = from_fallback and cursor_part(win, buf) or "%l:%c  %p%% "
  table.insert(right, cursor_text)

  local right_str = table.concat(right, " │ ")
  local head_str = table.concat(left_head, " │ ")
  local prefix_w = tree_w > 0 and (tree_w + 1) or 0
  -- Reserve room for ` │ ` between head and file, plus a minimum 2-column gap before right side.
  local avail = vim.o.columns - prefix_w - plain_width(head_str) - plain_width(right_str) - 5
  local file_str = file_part(buf, avail)

  return tree_offset_prefix(tree_w) .. head_str .. " │ %<" .. file_str .. "%=" .. right_str
end

function M.setup()
  if _setup_done then
    return
  end
  _setup_done = true

  vim.o.laststatus = 3
  vim.o.showmode = false
  vim.o.statusline = "%!v:lua.require('config.statusline').render()"

  local group = vim.api.nvim_create_augroup("NvimCoreStatusline", { clear = true })
  vim.api.nvim_create_autocmd({ "VimEnter", "DirChanged", "FocusGained", "BufWritePost" }, {
    group = group,
    callback = function()
      M.refresh_branch()
    end,
  })

  vim.api.nvim_create_autocmd({ "BufEnter", "WinEnter", "TermOpen" }, {
    group = group,
    callback = function()
      vim.cmd("redrawstatus")
    end,
  })

  M.refresh_branch()
end

return M
