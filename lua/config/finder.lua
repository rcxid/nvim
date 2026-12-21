-- Fuzzy file finder & live grep with dual-pane preview powered by nvim_core.finder.

local settings = require("config.settings")
local split_float = require("ui.split_float")

local M = {}

local _ui = nil
local _prompt_win = nil
local _prompt_buf = nil
local _root = nil
local _mode = "files" -- "files" | "grep"
local _all_files = {}
local _matches = {}
local _selected = 1
local _closing = false

local function core_finder()
  return require("nvim_core").finder
end

local function effective_max_results()
  local n = settings.get("finder", "max_results")
  if type(n) ~= "number" or n < 10 then
    return 100
  end
  return math.min(math.floor(n), 500)
end

local function effective_preview_lines()
  local n = settings.get("finder", "preview_lines")
  if type(n) ~= "number" or n < 20 then
    return 200
  end
  return math.min(math.floor(n), 500)
end

local function effective_show_hidden()
  return settings.get("finder", "show_hidden") == true
end

local function effective_skip_binary()
  return settings.get("finder", "skip_binary") ~= false
end

local function find_editor_win()
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    local cfg = vim.api.nvim_win_get_config(win)
    if not cfg.relative or cfg.relative == "" then
      local buf = vim.api.nvim_win_get_buf(win)
      if vim.bo[buf].buftype == "" and vim.bo[buf].filetype ~= "nvim_core_tree" then
        return win
      end
    end
  end
  return nil
end

local function open_in_editor(path, line, col)
  local target = find_editor_win()
  if target then
    vim.api.nvim_set_current_win(target)
  else
    vim.cmd("rightbelow vsplit")
  end
  vim.cmd("edit " .. vim.fn.fnameescape(path))
  if line and line > 0 then
    local max_line = vim.api.nvim_buf_line_count(0)
    local target_line = math.min(line, max_line)
    local target_col = math.max((col or 1) - 1, 0)
    pcall(vim.api.nvim_win_set_cursor, 0, { target_line, target_col })
    vim.cmd("normal! zz")
  end
end

local function detect_filetype(path)
  local ft = vim.filetype.match({ filename = path })
  return ft or ""
end

local function current_match()
  if #_matches == 0 then
    return nil
  end
  return _matches[_selected]
end

local function render_preview()
  if not _ui or not _ui.is_open() then
    return
  end

  local match = current_match()
  if not match then
    local msg = _mode == "grep" and "Type to search file contents." or "No matching files."
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", { msg }, {
      { line = 0, col_start = 0, col_end = #msg, group = "Comment" },
    })
    return
  end

  local abs_path = vim.fs.joinpath(_root, match.rel_path)
  local max_lines = effective_preview_lines()
  if _mode == "grep" and match.line and match.line > max_lines then
    max_lines = match.line + 50
  end

  local ok, result = pcall(core_finder().preview, abs_path, max_lines, effective_skip_binary())
  if not ok then
    local err_lines = vim.split("Preview error: " .. tostring(result), "\n", { plain = true })
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", err_lines, {
      { line = 0, col_start = 0, col_end = #err_lines[1], group = "DiagnosticError" },
    })
    return
  end

  if result.is_binary then
    local msg = "(binary file - preview skipped)"
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", { msg }, {
      { line = 0, col_start = 0, col_end = #msg, group = "Comment" },
    })
    return
  end

  local lines = result.lines or {}
  if #lines == 0 then
    local msg = "(empty file)"
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", { msg }, {
      { line = 0, col_start = 0, col_end = #msg, group = "Comment" },
    })
    return
  end

  local hls = nil
  if _mode == "grep" and match.line and match.line >= 1 and match.line <= #lines then
    local row = match.line - 1
    hls = {
      { line = row, col_start = 0, col_end = #lines[match.line], group = "Search" },
    }
  end

  _ui.set_lines("right", lines, hls)
  vim.bo[_ui.right_buf].filetype = detect_filetype(abs_path)

  if _mode == "grep" and match.line and match.line >= 1 and match.line <= #lines then
    pcall(vim.api.nvim_win_set_cursor, _ui.right_win, { match.line, 0 })
    vim.api.nvim_win_call(_ui.right_win, function()
      vim.cmd("normal! zz")
    end)
  end
end

local function render_results()
  if not _ui or not _ui.is_open() then
    return
  end

  if #_matches == 0 then
    local msg = _mode == "grep" and "(no content matches)" or "(no matches)"
    _ui.set_lines("left", { msg }, {
      { line = 0, col_start = 0, col_end = #msg, group = "Comment" },
    })
    _selected = 1
    render_preview()
    return
  end

  local lines = {}
  local hls = {}
  if _mode == "grep" then
    for idx, item in ipairs(_matches) do
      local loc = string.format("%s:%d", item.rel_path, item.line)
      local snippet = vim.trim(item.text or "")
      local line_text = string.format(" %s  %s", loc, snippet)
      table.insert(lines, line_text)
      table.insert(hls, { line = idx - 1, col_start = 1, col_end = 1 + #loc, group = "Comment" })
    end
  else
    for idx, item in ipairs(_matches) do
      local text = " " .. item.rel_path
      table.insert(lines, text)
      local slash = item.rel_path:match("^.*()/")
      if slash and slash > 1 then
        table.insert(hls, { line = idx - 1, col_start = 1, col_end = slash + 1, group = "Comment" })
      end
    end
  end

  _ui.set_lines("left", lines, hls)
  _selected = math.min(math.max(_selected, 1), #_matches)
  vim.api.nvim_win_set_cursor(_ui.left_win, { _selected, 0 })
  render_preview()
end

function M.set_query(query)
  if not _ui or not _ui.is_open() then
    return
  end
  if _mode == "grep" then
    _matches = core_finder().grep_files(_root, _all_files, query or "", effective_max_results())
  else
    _matches = core_finder().match_files(_all_files, query or "", effective_max_results())
  end
  _selected = 1
  render_results()
end

function M.move(delta)
  if #_matches == 0 or not _ui or not _ui.is_open() then
    return
  end
  _selected = _selected + delta
  if _selected < 1 then
    _selected = #_matches
  elseif _selected > #_matches then
    _selected = 1
  end
  vim.api.nvim_win_set_cursor(_ui.left_win, { _selected, 0 })
  render_preview()
end

function M.close()
  if _closing then
    return
  end
  _closing = true

  vim.cmd("stopinsert")
  if _prompt_win and vim.api.nvim_win_is_valid(_prompt_win) then
    pcall(vim.api.nvim_win_close, _prompt_win, true)
  end
  _prompt_win = nil
  _prompt_buf = nil

  if _ui then
    local ui = _ui
    _ui = nil
    ui.close()
  end

  _all_files = {}
  _matches = {}
  _selected = 1
  _closing = false
end

function M.open_selected()
  local match = current_match()
  if not match or not _root then
    return
  end
  local abs_path = vim.fs.joinpath(_root, match.rel_path)
  local line = match.line
  local col = match.col
  M.close()
  open_in_editor(abs_path, line, col)
end

local function open_prompt_above_left(title)
  local left_cfg = vim.api.nvim_win_get_config(_ui.left_win)
  local row = math.max(left_cfg.row - 3, 0)

  local pbuf = vim.api.nvim_create_buf(false, true)
  vim.bo[pbuf].buftype = "nofile"
  vim.bo[pbuf].bufhidden = "wipe"
  vim.bo[pbuf].swapfile = false

  local pwin = vim.api.nvim_open_win(pbuf, true, {
    relative = "editor",
    row = row,
    col = left_cfg.col,
    width = left_cfg.width,
    height = 1,
    style = "minimal",
    border = "rounded",
    title = " " .. title .. " ",
    title_pos = "left",
  })
  vim.wo[pwin].winhighlight = "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title"

  _prompt_buf = pbuf
  _prompt_win = pwin

  local opts = { buffer = pbuf, nowait = true, silent = true }
  for _, mode in ipairs({ "i", "n" }) do
    vim.keymap.set(mode, "<CR>", M.open_selected, opts)
    vim.keymap.set(mode, "<Esc>", M.close, opts)
    vim.keymap.set(mode, "<C-c>", M.close, opts)
    vim.keymap.set(mode, "<C-n>", function()
      M.move(1)
    end, opts)
    vim.keymap.set(mode, "<C-p>", function()
      M.move(-1)
    end, opts)
    vim.keymap.set(mode, "<Down>", function()
      M.move(1)
    end, opts)
    vim.keymap.set(mode, "<Up>", function()
      M.move(-1)
    end, opts)
  end

  local group = vim.api.nvim_create_augroup("NvimCoreFinder_" .. pbuf, { clear = true })
  vim.api.nvim_create_autocmd({ "TextChanged", "TextChangedI" }, {
    group = group,
    buffer = pbuf,
    callback = function()
      local line = vim.api.nvim_buf_get_lines(pbuf, 0, 1, false)[1] or ""
      M.set_query(line)
    end,
  })
  vim.api.nvim_create_autocmd("WinClosed", {
    group = group,
    buffer = pbuf,
    callback = function(ev)
      if tonumber(ev.match) == _prompt_win then
        M.close()
      end
    end,
  })
end

local function open_mode(mode, title, root)
  if _ui and _ui.is_open() then
    M.close()
    return
  end

  _mode = mode
  _root = (root and root ~= "") and root or vim.fn.getcwd()
  _all_files = core_finder().collect(_root, effective_show_hidden())

  _ui = split_float.open({
    left_title = "Results",
    right_title = "Preview",
    left_ratio = 0.45,
    height_ratio = 0.65,
    on_close = function()
      if not _closing then
        M.close()
      end
    end,
  })

  -- Shift dual-pane slightly downward so the 1-line prompt sits neatly above left pane.
  for _, win in ipairs({ _ui.left_win, _ui.right_win }) do
    local cfg = vim.api.nvim_win_get_config(win)
    cfg.row = cfg.row + 2
    vim.api.nvim_win_set_config(win, cfg)
  end

  open_prompt_above_left(title)
  M.set_query("")
  vim.cmd("startinsert")
end

function M.find_files(root)
  open_mode("files", "Find Files", root)
end

function M.live_grep(root)
  open_mode("grep", "Live Grep", root)
end

return M
