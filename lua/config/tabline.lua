-- Minimal native Lua buffer tabline (zero third-party plugins).

local M = {}

local _hovered_buf = nil
local _tab_ranges = {}
local _setup_done = false

local function escape_statusline(text)
  return (text:gsub("%%", "%%%%"))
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

function M.click(bufnr)
  if not bufnr or not vim.api.nvim_buf_is_valid(bufnr) then
    return
  end

  local cur_win = vim.api.nvim_get_current_win()
  local cur_buf = vim.api.nvim_win_get_buf(cur_win)
  local cur_cfg = vim.api.nvim_win_get_config(cur_win)
  local is_special = (cur_cfg.relative and cur_cfg.relative ~= "")
    or vim.bo[cur_buf].buftype ~= ""
    or vim.bo[cur_buf].filetype == "nvim_core_tree"

  if is_special then
    local target = find_editor_win()
    if target then
      vim.api.nvim_set_current_win(target)
    else
      vim.cmd("rightbelow vsplit")
    end
  end

  vim.api.nvim_set_current_buf(bufnr)
end

function M.close(bufnr)
  if not bufnr or not vim.api.nvim_buf_is_valid(bufnr) then
    return
  end
  if vim.bo[bufnr].modified then
    vim.notify("nvim_core: buffer has unsaved changes", vim.log.levels.WARN)
    return
  end

  if vim.api.nvim_get_current_buf() == bufnr then
    local fallback = nil
    for _, buf in ipairs(vim.api.nvim_list_bufs()) do
      if buf ~= bufnr and vim.bo[buf].buflisted and vim.bo[buf].buftype == "" then
        fallback = buf
        break
      end
    end
    if fallback then
      vim.api.nvim_set_current_buf(fallback)
    end
  end

  pcall(vim.api.nvim_buf_delete, bufnr, { force = false })
  vim.cmd("redrawtabline")
end

local function pad_to_width(text, width)
  local display_w = vim.fn.strdisplaywidth(text)
  if display_w >= width then
    return vim.fn.strcharpart(text, 0, width)
  end
  return text .. string.rep(" ", width - display_w)
end

local function tree_offset_prefix()
  local ok, core = pcall(require, "nvim_core")
  if not ok or not core.tree or not core.tree.width then
    return "", 0
  end
  local w = core.tree.width()
  if w <= 0 then
    return "", 0
  end
  local title = " Explorer"
  local padded = escape_statusline(pad_to_width(title, w))
  return "%#Normal#" .. padded .. "%#WinSeparator#│", w + 1
end

local function handle_mouse_move()
  local pos = vim.fn.getmousepos()
  local next_hover = nil
  if pos.screenrow == 1 then
    local col = pos.screencol
    for _, range in ipairs(_tab_ranges) do
      if col >= range.start_col and col <= range.end_col then
        next_hover = range.buf
        break
      end
    end
  end
  if next_hover ~= _hovered_buf then
    _hovered_buf = next_hover
    vim.schedule(function()
      vim.cmd("redrawtabline")
    end)
  end
  return "<MouseMove>"
end

function M.render()
  local current = vim.api.nvim_get_current_buf()
  local parts = {}
  local prefix, prefix_w = tree_offset_prefix()
  local ranges = {}
  local col = prefix_w + 1

  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if vim.bo[buf].buflisted and vim.bo[buf].buftype == "" then
      local raw_name = vim.api.nvim_buf_get_name(buf)
      local is_current = buf == current
      local is_modified = vim.bo[buf].modified

      if raw_name ~= "" or is_current or is_modified then
        local name = raw_name ~= "" and vim.fn.fnamemodify(raw_name, ":t") or "[No Name]"
        local hl = is_current and "%#TabLineSel#" or "%#TabLine#"
        local is_hovered = buf == _hovered_buf

        -- Symmetric 3-column left/right slots keep the filename centered with zero shift on hover.
        local label = "   " .. escape_statusline(name)
        local right_slot = is_hovered and " × " or (is_modified and " ● " or "   ")
        local total_w = 3 + vim.fn.strdisplaywidth(name) + 3
        table.insert(ranges, { buf = buf, start_col = col, end_col = col + total_w - 1 })
        col = col + total_w

        local open_part = string.format("%s%%%d@v:lua.require'config.tabline'.click@%s%%T", hl, buf, label)
        local close_part = string.format("%s%%%d@v:lua.require'config.tabline'.close@%s%%T", hl, buf, right_slot)
        table.insert(parts, open_part .. close_part)
      end
    end
  end

  _tab_ranges = ranges

  if #parts == 0 then
    return prefix .. "%#TabLineFill#"
  end

  return prefix .. table.concat(parts, "") .. "%#TabLineFill#"
end

function M.setup()
  vim.o.showtabline = 2
  vim.o.mousemoveevent = true
  vim.o.tabline = "%!v:lua.require('config.tabline').render()"

  if _setup_done then
    return
  end
  _setup_done = true

  vim.keymap.set({ "n", "i", "v" }, "<MouseMove>", handle_mouse_move, { expr = true, silent = true })
end

return M
