-- Persistent scratch file manager with dual-pane list & preview UI.

local settings = require("config.settings")
local split_float = require("ui.split_float")

local M = {}

local _ui = nil
local _files = {}
local CUSTOM_CHOICE = "+ Custom..."

local function core_scratch()
  return require("nvim_core").scratch
end

function M.scratch_dir()
  return vim.fs.joinpath(vim.fn.stdpath("data"), "nvim_core", "scratch")
end

local function effective_file_types()
  local types = settings.get("scratch", "file_types")
  if type(types) ~= "table" or #types == 0 then
    local fallback = settings.get("scratch", "default_ext") or "md"
    return { fallback }
  end
  return types
end

local function effective_preview_lines()
  local n = settings.get("scratch", "preview_lines")
  if type(n) ~= "number" or n < 20 then
    return 200
  end
  return math.min(math.floor(n), 500)
end

local function remember_file_type(ext)
  local current = vim.deepcopy(effective_file_types())
  for _, existing in ipairs(current) do
    if tostring(existing):lower() == ext then
      return
    end
  end
  table.insert(current, ext)
  settings.set("scratch", "file_types", current)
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

local function open_in_editor(path)
  local target = find_editor_win()
  if target then
    vim.api.nvim_set_current_win(target)
  else
    vim.cmd("rightbelow vsplit")
  end
  vim.cmd("edit " .. vim.fn.fnameescape(path))
end

local function format_size(bytes)
  if bytes >= 1024 * 1024 then
    return string.format("%.1fM", bytes / (1024 * 1024))
  elseif bytes >= 1024 then
    return string.format("%.1fK", bytes / 1024)
  end
  return string.format("%dB", bytes)
end

local function format_mtime(secs)
  if not secs or secs <= 0 then
    return ""
  end
  return os.date("%Y-%m-%d %H:%M", secs)
end

local function current_file()
  if not _ui or not _ui.is_open() then
    return nil
  end
  local line = vim.api.nvim_win_get_cursor(_ui.left_win)[1]
  return _files[line]
end

local function detect_filetype(path)
  local ft = vim.filetype.match({ filename = path })
  return ft or ""
end

local function render_preview()
  if not _ui or not _ui.is_open() then
    return
  end

  local file = current_file()
  if not file then
    vim.bo[_ui.right_buf].filetype = ""
    local msg1 = "No scratch file selected."
    local msg2 = "Press n to create one."
    _ui.set_lines("right", { msg1, "", msg2 }, {
      { line = 0, col_start = 0, col_end = #msg1, group = "Comment" },
      { line = 2, col_start = 0, col_end = #msg2, group = "Comment" },
    })
    return
  end

  local ok, lines = pcall(core_scratch().preview, file.path, effective_preview_lines())
  if not ok then
    local err_lines = vim.split("Preview error: " .. tostring(lines), "\n", { plain = true })
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", err_lines, {
      { line = 0, col_start = 0, col_end = #err_lines[1], group = "DiagnosticError" },
    })
    return
  end

  if #lines == 0 then
    lines = { "(empty file)" }
    vim.bo[_ui.right_buf].filetype = ""
    _ui.set_lines("right", lines, {
      { line = 0, col_start = 0, col_end = #lines[1], group = "Comment" },
    })
    return
  end

  _ui.set_lines("right", lines, nil)
  vim.bo[_ui.right_buf].filetype = detect_filetype(file.path)
end

local function render_list(preserve_cursor)
  if not _ui or not _ui.is_open() then
    return
  end

  local prev_line = preserve_cursor and vim.api.nvim_win_get_cursor(_ui.left_win)[1] or 1
  _files = core_scratch().list(M.scratch_dir())

  if #_files == 0 then
    local msg = "(no scratch files yet - press n to create)"
    _ui.set_lines("left", { msg }, {
      { line = 0, col_start = 0, col_end = #msg, group = "Comment" },
    })
    render_preview()
    return
  end

  local lines = {}
  local hls = {}
  for idx, file in ipairs(_files) do
    local meta = string.format("%s  %s", format_size(file.size), format_mtime(file.modified_secs))
    local line = string.format(" %-24s  %s", file.name, meta)
    local row = idx - 1
    table.insert(lines, line)
    local meta_start = #line - #meta
    table.insert(hls, { line = row, col_start = meta_start, col_end = #line, group = "Comment" })
  end

  _ui.set_lines("left", lines, hls)
  local target = math.min(math.max(prev_line, 1), #_files)
  vim.api.nvim_win_set_cursor(_ui.left_win, { target, 0 })
  render_preview()
end

function M.create_with_ext(name, ext, remember)
  local ok_norm, safe_ext = pcall(core_scratch().normalize_ext, ext)
  if not ok_norm then
    vim.notify("nvim_core: " .. tostring(safe_ext), vim.log.levels.WARN)
    return nil
  end
  if remember then
    remember_file_type(safe_ext)
  end
  local today = os.date("%Y%m%d")
  local ok_create, path = pcall(core_scratch().create, M.scratch_dir(), name or "", safe_ext, today)
  if not ok_create then
    vim.notify("nvim_core: " .. tostring(path), vim.log.levels.WARN)
    return nil
  end
  return path
end

local function prompt_filename_and_open(ext, remember)
  vim.ui.input({
    prompt = string.format("Scratch name (blank = scratch-%s-NNNNNN.%s): ", os.date("%Y%m%d"), ext),
  }, function(input)
    if input == nil then
      return
    end
    local path = M.create_with_ext(input, ext, remember)
    if not path then
      return
    end
    M.close()
    open_in_editor(path)
  end)
end

function M.new_file()
  local options = vim.deepcopy(effective_file_types())
  table.insert(options, CUSTOM_CHOICE)

  vim.ui.select(options, { prompt = "Scratch file type:" }, function(choice)
    if not choice then
      return
    end
    if choice == CUSTOM_CHOICE then
      vim.ui.input({ prompt = "Custom extension (e.g. sql, py, sh): " }, function(ext_input)
        if not ext_input or vim.trim(ext_input) == "" then
          return
        end
        local ok_norm, safe_ext = pcall(core_scratch().normalize_ext, ext_input)
        if not ok_norm then
          vim.notify("nvim_core: " .. tostring(safe_ext), vim.log.levels.WARN)
          return
        end
        prompt_filename_and_open(safe_ext, true)
      end)
    else
      prompt_filename_and_open(choice, false)
    end
  end)
end

function M.open_selected()
  local file = current_file()
  if not file then
    return
  end
  M.close()
  open_in_editor(file.path)
end

function M.delete_selected()
  local file = current_file()
  if not file then
    return
  end
  vim.ui.select({ "No", "Yes" }, { prompt = "Delete scratch file " .. file.name .. "?" }, function(choice)
    if choice ~= "Yes" then
      return
    end
    local ok, err = pcall(core_scratch().delete, M.scratch_dir(), file.path)
    if not ok then
      vim.notify("nvim_core: " .. tostring(err), vim.log.levels.WARN)
      return
    end
    render_list(true)
  end)
end

function M.close()
  if _ui then
    local ui = _ui
    _ui = nil
    _files = {}
    ui.close()
  end
end

function M.open_list()
  if _ui and _ui.is_open() then
    vim.api.nvim_set_current_win(_ui.left_win)
    render_list(true)
    return
  end

  _ui = split_float.open({
    left_title = "Scratch Files",
    right_title = "Preview",
    left_ratio = 0.42,
    on_close = function()
      _ui = nil
      _files = {}
    end,
  })

  local buf = _ui.left_buf
  local map_opts = { buffer = buf, nowait = true, silent = true }

  vim.keymap.set("n", "q", M.close, map_opts)
  vim.keymap.set("n", "<Esc>", M.close, map_opts)
  vim.keymap.set("n", "<CR>", M.open_selected, map_opts)
  vim.keymap.set("n", "n", M.new_file, map_opts)
  vim.keymap.set("n", "d", M.delete_selected, map_opts)
  vim.keymap.set("n", "R", function()
    render_list(true)
  end, map_opts)

  vim.api.nvim_create_autocmd("CursorMoved", {
    buffer = buf,
    callback = render_preview,
  })

  render_list(false)
end

function M.toggle_list()
  if _ui and _ui.is_open() then
    M.close()
  else
    M.open_list()
  end
end

return M
