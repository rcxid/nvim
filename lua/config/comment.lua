local M = {}

local function core_comment()
  return require("nvim_core").comment
end

--- Toggle line comments for 1-based inclusive line range [line1, line2].
---@param line1 integer
---@param line2 integer
function M.toggle_range(line1, line2)
  local bufnr = vim.api.nvim_get_current_buf()
  local commentstring = vim.bo[bufnr].commentstring
  if not commentstring or commentstring == "" then
    vim.notify("commentstring is empty for current buffer", vim.log.levels.WARN)
    return
  end

  local start_idx = math.max(line1 - 1, 0)
  local end_idx = math.max(line2, start_idx)
  local lines = vim.api.nvim_buf_get_lines(bufnr, start_idx, end_idx, false)
  if #lines == 0 then
    return
  end

  local pad_space = require("config.settings").get("comment", "pad_space")
  if pad_space == nil then
    pad_space = true
  end

  local updated = core_comment().toggle_lines_with_options(lines, commentstring, pad_space)
  vim.api.nvim_buf_set_lines(bufnr, start_idx, end_idx, false, updated)
end

function M.toggle_current_line()
  local line = vim.api.nvim_win_get_cursor(0)[1]
  M.toggle_range(line, line)
end

function M.toggle_visual_selection()
  local start_line = vim.api.nvim_buf_get_mark(0, "<")[1]
  local end_line = vim.api.nvim_buf_get_mark(0, ">")[1]
  if start_line > end_line then
    start_line, end_line = end_line, start_line
  end
  M.toggle_range(start_line, end_line)
end

return M
