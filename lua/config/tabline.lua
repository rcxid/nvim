-- Minimal native Lua buffer tabline (zero third-party plugins).

local M = {}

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
    return ""
  end
  local w = core.tree.width()
  if w <= 0 then
    return ""
  end
  local title = " Explorer"
  local padded = escape_statusline(pad_to_width(title, w))
  return "%#Normal#" .. padded .. "%#WinSeparator#│"
end

function M.render()
  local current = vim.api.nvim_get_current_buf()
  local parts = {}
  local prefix = tree_offset_prefix()

  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if vim.bo[buf].buflisted and vim.bo[buf].buftype == "" then
      local raw_name = vim.api.nvim_buf_get_name(buf)
      local is_current = buf == current
      local is_modified = vim.bo[buf].modified

      if raw_name ~= "" or is_current or is_modified then
        local name = raw_name ~= "" and vim.fn.fnamemodify(raw_name, ":t") or "[No Name]"
        local hl = is_current and "%#TabLineSel#" or "%#TabLine#"
        local mod = is_modified and " +" or ""
        local label = " " .. escape_statusline(name) .. mod .. " "
        local open_part = string.format("%s%%%d@v:lua.require'config.tabline'.click@%s%%T", hl, buf, label)
        local close_part = string.format("%s%%%d@v:lua.require'config.tabline'.close@× %%T", hl, buf)
        table.insert(parts, open_part .. close_part)
      end
    end
  end

  if #parts == 0 then
    return prefix .. "%#TabLineFill#"
  end

  return prefix .. table.concat(parts, "") .. "%#TabLineFill#"
end

function M.setup()
  vim.o.showtabline = 2
  vim.o.tabline = "%!v:lua.require('config.tabline').render()"
end

return M
