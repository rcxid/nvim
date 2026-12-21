-- Schema-driven dual-pane Settings UI for nvim_core.

local settings = require("config.settings")
local split_float = require("ui.split_float")

local M = {}

local _ui = nil
local _entries = {} -- 1-based line index -> { kind = "header"|"item", spec = ..., item = ... }

local function deep_equal(a, b)
  if type(a) ~= type(b) then
    return false
  end
  if type(a) ~= "table" then
    return a == b
  end
  for k, v in pairs(a) do
    if not deep_equal(v, b[k]) then
      return false
    end
  end
  for k in pairs(b) do
    if a[k] == nil then
      return false
    end
  end
  return true
end

local function format_value(value, kind)
  local ktype = kind and kind.type or ""
  if ktype == "bool" then
    return value and "[x]" or "[ ]"
  elseif ktype == "keymap" then
    if type(value) == "table" then
      return #value > 0 and table.concat(value, ", ") or "(unbound)"
    end
    return (value and value ~= "") and tostring(value) or "(unbound)"
  elseif type(value) == "table" then
    return table.concat(value, ", ")
  end
  return tostring(value)
end

local function conflicts_for_action(action_id)
  local matches = {}
  for _, c in ipairs(settings.detect_conflicts()) do
    for _, act in ipairs(c.actions) do
      if act == action_id then
        table.insert(matches, c)
        break
      end
    end
  end
  return matches
end

local function current_entry()
  if not _ui or not _ui.is_open() then
    return nil
  end
  local line = vim.api.nvim_win_get_cursor(_ui.left_win)[1]
  return _entries[line]
end

local function render_right()
  if not _ui or not _ui.is_open() then
    return
  end

  local entry = current_entry()
  local lines = {}
  local hls = {}

  local function add_line(text, group)
    local row = #lines
    table.insert(lines, text)
    if group and #text > 0 then
      table.insert(hls, { line = row, col_start = 0, col_end = #text, group = group })
    end
  end

  if not entry then
    add_line("No setting selected.", "Comment")
  elseif entry.kind == "header" then
    add_line(entry.spec.name .. " (" .. entry.spec.id .. ")", "Title")
    add_line("")
    add_line("Settings count: " .. tostring(#entry.spec.settings), "Comment")
    add_line("")
    add_line("Move to an item with j/k to inspect or edit.", "Comment")
  else
    local spec = entry.spec
    local item = entry.item
    local action_id = spec.id .. "." .. item.key
    local value = settings.get(spec.id, item.key)
    local modified = not deep_equal(value, item.default)

    add_line(action_id, "Title")
    add_line("")
    add_line(item.label, "Normal")
    if item.description and item.description ~= "" then
      add_line(item.description, "Comment")
    end
    add_line("")

    add_line("Type:     " .. (item.kind and item.kind.type or "unknown"), "Identifier")
    if item.kind and item.kind.type == "keymap" and item.kind.modes then
      add_line("Modes:    " .. table.concat(item.kind.modes, ", "), "Identifier")
    elseif item.kind and item.kind.type == "enum" and item.kind.options then
      add_line("Options:  " .. table.concat(item.kind.options, ", "), "Identifier")
    elseif item.kind and item.kind.type == "int" then
      local range = string.format(
        "%s .. %s",
        item.kind.min ~= nil and tostring(item.kind.min) or "-inf",
        item.kind.max ~= nil and tostring(item.kind.max) or "+inf"
      )
      add_line("Range:    " .. range, "Identifier")
    end

    add_line("Current:  " .. format_value(value, item.kind), modified and "DiagnosticWarn" or "String")
    add_line("Default:  " .. format_value(item.default, item.kind), "Comment")
    add_line("Status:   " .. (modified and "modified" or "default"), modified and "DiagnosticWarn" or "Comment")

    if item.kind and item.kind.type == "keymap" then
      local conflicts = conflicts_for_action(action_id)
      if #conflicts > 0 then
        add_line("")
        add_line("Conflicts:", "DiagnosticError")
        for _, c in ipairs(conflicts) do
          add_line(
            string.format("  [%s] %s -> %s", c.mode, c.lhs, table.concat(c.actions, ", ")),
            "DiagnosticError"
          )
        end
      end
    end
  end

  add_line("")
  add_line("────────────────────────────────", "Comment")
  add_line("Config: " .. settings.config_path(), "Comment")
  add_line("Keys:   Enter/e edit  r reset  q close", "Comment")

  _ui.set_lines("right", lines, hls)
end

local function render_left(preserve_cursor)
  if not _ui or not _ui.is_open() then
    return
  end

  local prev_line = preserve_cursor and vim.api.nvim_win_get_cursor(_ui.left_win)[1] or nil
  local lines = {}
  local hls = {}
  _entries = {}

  for s_idx, spec in ipairs(settings.schemas()) do
    local header_row = #lines
    local header_text = "▾ " .. spec.name
    table.insert(lines, header_text)
    table.insert(hls, { line = header_row, col_start = 0, col_end = #header_text, group = "Title" })
    _entries[#lines] = { kind = "header", spec = spec }

    for _, item in ipairs(spec.settings) do
      local value = settings.get(spec.id, item.key)
      local modified = not deep_equal(value, item.default)
      local marker = modified and "*" or " "
      local val_str = format_value(value, item.kind)
      local has_conflict = item.kind
        and item.kind.type == "keymap"
        and #conflicts_for_action(spec.id .. "." .. item.key) > 0

      local prefix = string.format("  %s %-22s ", marker, item.label)
      local row_text = prefix .. val_str
      local row_idx = #lines
      table.insert(lines, row_text)

      if modified then
        table.insert(hls, { line = row_idx, col_start = 2, col_end = 3, group = "DiagnosticWarn" })
      end
      local val_group = has_conflict and "DiagnosticError" or (modified and "DiagnosticWarn" or "String")
      table.insert(hls, { line = row_idx, col_start = #prefix, col_end = #row_text, group = val_group })

      _entries[#lines] = { kind = "item", spec = spec, item = item }
    end

    if s_idx < #settings.schemas() then
      table.insert(lines, "")
      _entries[#lines] = nil
    end
  end

  if #lines == 0 then
    table.insert(lines, "No configurable plugins registered.")
  end

  _ui.set_lines("left", lines, hls)

  local target_line = prev_line
  if not target_line or target_line < 1 or target_line > #lines then
    target_line = 1
    for idx, entry in pairs(_entries) do
      if entry.kind == "item" then
        target_line = idx
        break
      end
    end
  end
  vim.api.nvim_win_set_cursor(_ui.left_win, { target_line, 0 })
  render_right()
end

local function parse_keymap_input(input)
  local keys = {}
  for part in input:gmatch("[^,]+") do
    local trimmed = vim.trim(part)
    if trimmed ~= "" then
      table.insert(keys, trimmed)
    end
  end
  return keys
end

function M.edit_current()
  local entry = current_entry()
  if not entry or entry.kind ~= "item" then
    return
  end

  local spec = entry.spec
  local item = entry.item
  local current = settings.get(spec.id, item.key)
  local ktype = item.kind and item.kind.type or ""

  local function apply(new_value)
    settings.set(spec.id, item.key, new_value)
    render_left(true)
  end

  if ktype == "bool" then
    apply(not current)
  elseif ktype == "enum" then
    local options = item.kind.options or {}
    vim.ui.select(options, { prompt = spec.id .. "." .. item.key .. ":" }, function(choice)
      if choice ~= nil then
        apply(choice)
      end
    end)
  elseif ktype == "string" then
    vim.ui.input({ prompt = spec.id .. "." .. item.key .. ": ", default = tostring(current or "") }, function(input)
      if input ~= nil then
        apply(input)
      end
    end)
  elseif ktype == "int" then
    vim.ui.input({ prompt = spec.id .. "." .. item.key .. ": ", default = tostring(current or "") }, function(input)
      if input == nil then
        return
      end
      local num = tonumber(input)
      if not num or math.floor(num) ~= num then
        vim.notify("nvim_core: expected an integer value", vim.log.levels.WARN)
        return
      end
      if item.kind.min ~= nil and num < item.kind.min then
        vim.notify("nvim_core: value must be >= " .. tostring(item.kind.min), vim.log.levels.WARN)
        return
      end
      if item.kind.max ~= nil and num > item.kind.max then
        vim.notify("nvim_core: value must be <= " .. tostring(item.kind.max), vim.log.levels.WARN)
        return
      end
      apply(num)
    end)
  elseif ktype == "keymap" then
    local default_str = format_value(current, item.kind)
    if default_str == "(unbound)" then
      default_str = ""
    end
    vim.ui.input({
      prompt = spec.id .. "." .. item.key .. " (comma-separated): ",
      default = default_str,
    }, function(input)
      if input == nil then
        return
      end
      apply(parse_keymap_input(input))
    end)
  elseif ktype == "string_list" then
    local default_str = format_value(current, item.kind)
    vim.ui.input({
      prompt = spec.id .. "." .. item.key .. " (comma-separated): ",
      default = default_str,
    }, function(input)
      if input == nil then
        return
      end
      apply(parse_keymap_input(input))
    end)
  end
end

function M.reset_current()
  local entry = current_entry()
  if not entry or entry.kind ~= "item" then
    return
  end
  settings.set(entry.spec.id, entry.item.key, vim.deepcopy(entry.item.default))
  render_left(true)
end

function M.close()
  if _ui then
    local ui = _ui
    _ui = nil
    ui.close()
  end
end

function M.open()
  if _ui and _ui.is_open() then
    vim.api.nvim_set_current_win(_ui.left_win)
    return
  end

  _ui = split_float.open({
    left_title = "Settings",
    right_title = "Details",
    on_close = function()
      _ui = nil
      _entries = {}
    end,
  })

  local buf = _ui.left_buf
  local map_opts = { buffer = buf, nowait = true, silent = true }

  vim.keymap.set("n", "q", M.close, map_opts)
  vim.keymap.set("n", "<Esc>", M.close, map_opts)
  vim.keymap.set("n", "<CR>", M.edit_current, map_opts)
  vim.keymap.set("n", "e", M.edit_current, map_opts)
  vim.keymap.set("n", "r", M.reset_current, map_opts)

  vim.api.nvim_create_autocmd("CursorMoved", {
    buffer = buf,
    callback = render_right,
  })

  render_left(false)
end

function M.toggle()
  if _ui and _ui.is_open() then
    M.close()
  else
    M.open()
  end
end

return M
