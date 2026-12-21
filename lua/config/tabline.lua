-- Minimal native Lua buffer tabline (zero third-party plugins).

local M = {}

local function escape_statusline(text)
  return (text:gsub("%%", "%%%%"))
end

function M.click(bufnr)
  if bufnr and vim.api.nvim_buf_is_valid(bufnr) then
    vim.api.nvim_set_current_buf(bufnr)
  end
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
  local ok, tree = pcall(require, "config.tree")
  if not ok or not tree.width then
    return ""
  end
  local w = tree.width()
  if w <= 0 then
    return ""
  end
  local title = tree.root_name and (" " .. tree.root_name()) or ""
  local padded = escape_statusline(pad_to_width(title, w))
  return "%#Title#" .. padded .. "%#WinSeparator#│"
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
