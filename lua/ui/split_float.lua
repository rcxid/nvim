-- Minimal dual-pane floating window primitive for nvim_core UIs.

local M = {}

local function create_scratch_buf()
  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].buftype = "nofile"
  vim.bo[buf].bufhidden = "wipe"
  vim.bo[buf].swapfile = false
  vim.bo[buf].modifiable = false
  return buf
end

local function compute_layout(opts)
  local ui_w = vim.o.columns
  local ui_h = math.max(vim.o.lines - vim.o.cmdheight - 1, 10)

  local total_w = math.min(math.max(math.floor(ui_w * (opts.width_ratio or 0.8)), 40), ui_w - 4)
  local total_h = math.min(math.max(math.floor(ui_h * (opts.height_ratio or 0.7)), 10), ui_h - 4)

  local gap = 2
  local left_w = math.max(math.floor((total_w - gap) * (opts.left_ratio or 0.52)), 20)
  local right_w = math.max(total_w - gap - left_w, 18)

  local row = math.max(math.floor((ui_h - total_h) / 2), 0)
  local col = math.max(math.floor((ui_w - (left_w + gap + right_w)) / 2), 0)

  return {
    left = {
      relative = "editor",
      row = row,
      col = col,
      width = left_w,
      height = total_h,
      style = "minimal",
      border = "rounded",
      title = opts.left_title and (" " .. opts.left_title .. " ") or nil,
      title_pos = opts.left_title and "left" or nil,
    },
    right = {
      relative = "editor",
      row = row,
      col = col + left_w + gap,
      width = right_w,
      height = total_h,
      style = "minimal",
      border = "rounded",
      title = opts.right_title and (" " .. opts.right_title .. " ") or nil,
      title_pos = opts.right_title and "left" or nil,
    },
  }
end

--- Open a dual-pane floating window.
---@param opts? { left_title?: string, right_title?: string, width_ratio?: number, height_ratio?: number, left_ratio?: number, on_close?: fun() }
function M.open(opts)
  opts = opts or {}

  local left_buf = create_scratch_buf()
  local right_buf = create_scratch_buf()
  local layout = compute_layout(opts)

  local left_win = vim.api.nvim_open_win(left_buf, true, layout.left)
  local right_win = vim.api.nvim_open_win(right_buf, false, layout.right)

  vim.wo[left_win].cursorline = true
  vim.wo[left_win].wrap = false
  vim.wo[right_win].wrap = true
  vim.wo[right_win].cursorline = false

  local winhl = opts.winhighlight or "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title"
  vim.wo[left_win].winhighlight = winhl
  vim.wo[right_win].winhighlight = winhl

  local ns = vim.api.nvim_create_namespace("nvim_core_split_float_" .. left_buf)
  local augroup = vim.api.nvim_create_augroup("NvimCoreSplitFloat_" .. left_buf, { clear = true })
  local closed = false

  local handle = {
    left_buf = left_buf,
    right_buf = right_buf,
    left_win = left_win,
    right_win = right_win,
    ns = ns,
  }

  function handle.is_open()
    return not closed and vim.api.nvim_win_is_valid(left_win)
  end

  function handle.close()
    if closed then
      return
    end
    closed = true
    pcall(vim.api.nvim_del_augroup_by_id, augroup)
    if vim.api.nvim_win_is_valid(right_win) then
      pcall(vim.api.nvim_win_close, right_win, true)
    end
    if vim.api.nvim_win_is_valid(left_win) then
      pcall(vim.api.nvim_win_close, left_win, true)
    end
    if opts.on_close then
      opts.on_close()
    end
  end

  function handle.set_lines(side, lines, highlights)
    local buf = side == "right" and right_buf or left_buf
    if not vim.api.nvim_buf_is_valid(buf) then
      return
    end
    vim.bo[buf].modifiable = true
    vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
    vim.bo[buf].modifiable = false

    vim.api.nvim_buf_clear_namespace(buf, ns, 0, -1)
    if highlights then
      for _, hl in ipairs(highlights) do
        vim.api.nvim_buf_set_extmark(buf, ns, hl.line, hl.col_start, {
          end_col = hl.col_end,
          hl_group = hl.group,
        })
      end
    end
  end

  vim.api.nvim_create_autocmd("VimResized", {
    group = augroup,
    callback = function()
      if closed then
        return
      end
      local updated = compute_layout(opts)
      if vim.api.nvim_win_is_valid(left_win) then
        vim.api.nvim_win_set_config(left_win, updated.left)
      end
      if vim.api.nvim_win_is_valid(right_win) then
        vim.api.nvim_win_set_config(right_win, updated.right)
      end
    end,
  })

  vim.api.nvim_create_autocmd("WinClosed", {
    group = augroup,
    callback = function(ev)
      local win_id = tonumber(ev.match)
      if win_id == left_win or win_id == right_win then
        handle.close()
      end
    end,
  })

  return handle
end

return M
