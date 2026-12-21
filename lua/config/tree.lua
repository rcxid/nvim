-- Left-side project file tree sidebar powered by nvim_core.tree.

local settings = require("config.settings")

local M = {}

local _win = nil
local _buf = nil
local _root = nil
local _root_expanded = true
local _expanded = {}
local _nodes = {}
local _show_hidden_override = nil
local _started_with_stdin = false
local _setup_done = false
local _ns = vim.api.nvim_create_namespace("nvim_core_tree")

local function core_tree()
  return require("nvim_core").tree
end

local function effective_show_hidden()
  if _show_hidden_override ~= nil then
    return _show_hidden_override
  end
  local val = settings.get("tree", "show_hidden")
  return val == true
end

local function effective_git_status()
  local val = settings.get("tree", "git_status")
  return val ~= false
end

local function git_hl_group(status)
  if status == "M" then
    return "DiagnosticWarn"
  elseif status == "A" or status == "?" then
    return "DiagnosticOk"
  elseif status == "D" or status == "U" then
    return "DiagnosticError"
  end
  return nil
end

local function effective_width()
  local val = settings.get("tree", "width")
  if type(val) ~= "number" or val < 18 then
    return 30
  end
  return math.min(math.floor(val), 80)
end

local function expanded_list()
  local out = {}
  for path, is_open in pairs(_expanded) do
    if is_open then
      table.insert(out, path)
    end
  end
  return out
end

local function is_open()
  return _win ~= nil and vim.api.nvim_win_is_valid(_win) and _buf ~= nil and vim.api.nvim_buf_is_valid(_buf)
end

local function find_editor_win()
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    if win ~= _win then
      local cfg = vim.api.nvim_win_get_config(win)
      if not cfg.relative or cfg.relative == "" then
        return win
      end
    end
  end
  return nil
end

function M.refresh()
  if not is_open() then
    return
  end

  local root = _root or vim.fn.getcwd()
  _root = root
  local prev_line = vim.api.nvim_win_get_cursor(_win)[1]

  local raw_nodes = core_tree().list(root, expanded_list(), effective_show_hidden(), effective_git_status())
  _nodes = {}

  local lines = {}
  local hls = {}

  local root_label = M.root_name()
  local root_prefix = _root_expanded and "▾ " or "▸ "
  local root_text = root_prefix .. root_label
  local root_git_hl = raw_nodes.root_git_status and git_hl_group(raw_nodes.root_git_status) or nil
  table.insert(lines, root_text)
  if root_git_hl then
    table.insert(hls, {
      line = 0,
      col_start = 0,
      col_end = #root_text,
      group = root_git_hl,
    })
  end
  _nodes[1] = {
    path = root,
    name = root_label,
    depth = -1,
    is_dir = true,
    expanded = _root_expanded,
    is_root = true,
  }

  if _root_expanded then
    for _, node in ipairs(raw_nodes) do
      local indent = string.rep("  ", node.depth + 1)
      local prefix = node.is_dir and (node.expanded and "▾ " or "▸ ") or "  "
      local text = indent .. prefix .. node.name
      local row = #lines
      table.insert(lines, text)
      local git_hl = node.git_status and git_hl_group(node.git_status) or nil
      if git_hl then
        table.insert(hls, {
          line = row,
          col_start = node.is_dir and #indent or (#indent + #prefix),
          col_end = #text,
          group = git_hl,
        })
      end
      _nodes[#lines] = node
    end
  end

  vim.bo[_buf].modifiable = true
  vim.api.nvim_buf_set_lines(_buf, 0, -1, false, lines)
  vim.bo[_buf].modifiable = false

  vim.api.nvim_buf_clear_namespace(_buf, _ns, 0, -1)
  for _, hl in ipairs(hls) do
    vim.api.nvim_buf_set_extmark(_buf, _ns, hl.line, hl.col_start, {
      end_col = hl.col_end,
      hl_group = hl.group,
    })
  end

  local max_line = math.max(#lines, 1)
  vim.api.nvim_win_set_cursor(_win, { math.min(prev_line, max_line), 0 })
end

local function current_node()
  if not is_open() then
    return nil
  end
  local line = vim.api.nvim_win_get_cursor(_win)[1]
  return _nodes[line]
end

local function jump_to_parent(node)
  local parent = vim.fn.fnamemodify(node.path, ":h")
  for idx, candidate in ipairs(_nodes) do
    if candidate.path == parent then
      vim.api.nvim_win_set_cursor(_win, { idx, 0 })
      return
    end
  end
end

function M.activate()
  local node = current_node()
  if not node then
    return
  end

  if node.is_root then
    _root_expanded = not _root_expanded
    M.refresh()
    return
  end

  if node.is_dir then
    if _expanded[node.path] then
      _expanded[node.path] = nil
    else
      _expanded[node.path] = true
    end
    M.refresh()
    return
  end

  local target = find_editor_win()
  if target then
    vim.api.nvim_set_current_win(target)
  else
    local tree_win = _win
    vim.cmd("rightbelow vsplit")
    if tree_win and vim.api.nvim_win_is_valid(tree_win) then
      vim.api.nvim_win_set_width(tree_win, effective_width())
    end
  end
  vim.cmd("edit " .. vim.fn.fnameescape(node.path))
  vim.cmd("redrawtabline")
end

function M.collapse_or_parent()
  local node = current_node()
  if not node then
    return
  end
  if node.is_root then
    if _root_expanded then
      _root_expanded = false
      M.refresh()
    end
    return
  end
  if node.is_dir and node.expanded then
    _expanded[node.path] = nil
    M.refresh()
    return
  end
  jump_to_parent(node)
end

function M.toggle_hidden()
  _show_hidden_override = not effective_show_hidden()
  M.refresh()
end

function M.is_open()
  return is_open()
end

function M.width()
  if not is_open() then
    return 0
  end
  return vim.api.nvim_win_get_width(_win)
end

function M.root_name()
  local root = _root or vim.fn.getcwd()
  local name = vim.fn.fnamemodify(root, ":t")
  return (name and name ~= "") and name or root
end

function M.close()
  if _win and vim.api.nvim_win_is_valid(_win) then
    pcall(vim.api.nvim_win_close, _win, true)
  end
  _win = nil
  _buf = nil
  _nodes = {}
  vim.cmd("redrawtabline")
end

function M.open(root)
  if root and root ~= "" then
    if root ~= _root then
      _expanded = {}
      _root_expanded = true
    end
    _root = root
  elseif not _root then
    _root = vim.fn.getcwd()
  end

  if is_open() then
    vim.api.nvim_set_current_win(_win)
    M.refresh()
    return
  end

  local buf = vim.api.nvim_create_buf(false, true)
  vim.bo[buf].buftype = "nofile"
  vim.bo[buf].bufhidden = "wipe"
  vim.bo[buf].swapfile = false
  vim.bo[buf].modifiable = false
  vim.bo[buf].filetype = "nvim_core_tree"

  local width = effective_width()
  vim.cmd("topleft vertical " .. tostring(width) .. "split")
  local win = vim.api.nvim_get_current_win()
  vim.api.nvim_win_set_buf(win, buf)

  vim.wo[win].number = false
  vim.wo[win].relativenumber = false
  vim.wo[win].signcolumn = "no"
  vim.wo[win].foldcolumn = "0"
  vim.wo[win].wrap = false
  vim.wo[win].cursorline = true
  vim.wo[win].winfixwidth = true
  vim.wo[win].winhighlight = "Normal:Normal,EndOfBuffer:Normal"

  _win = win
  _buf = buf

  local map_opts = { buffer = buf, nowait = true, silent = true }
  vim.keymap.set("n", "<CR>", M.activate, map_opts)
  vim.keymap.set("n", "l", M.activate, map_opts)
  vim.keymap.set("n", "h", M.collapse_or_parent, map_opts)
  vim.keymap.set("n", "H", M.toggle_hidden, map_opts)
  vim.keymap.set("n", "R", M.refresh, map_opts)
  vim.keymap.set("n", "q", M.close, map_opts)

  local augroup = vim.api.nvim_create_augroup("NvimCoreTree_" .. buf, { clear = true })

  vim.api.nvim_create_autocmd("BufWritePost", {
    group = augroup,
    callback = function()
      if is_open() then
        M.refresh()
      end
    end,
  })

  vim.api.nvim_create_autocmd("WinClosed", {
    group = augroup,
    buffer = buf,
    callback = function(ev)
      if tonumber(ev.match) == _win then
        pcall(vim.api.nvim_del_augroup_by_id, augroup)
        _win = nil
        _buf = nil
        _nodes = {}
        vim.schedule(function()
          vim.cmd("redrawtabline")
        end)
      end
    end,
  })

  M.refresh()
  vim.cmd("redrawtabline")
end

function M.toggle()
  if is_open() then
    M.close()
  else
    M.open()
  end
end

local function should_auto_open()
  if settings.get("tree", "auto_open") == false then
    return false
  end
  if _started_with_stdin then
    return false
  end
  if vim.fn.argc() > 0 then
    return false
  end
  if #vim.api.nvim_list_uis() == 0 then
    return false
  end
  return true
end

function M.setup()
  if _setup_done then
    return
  end
  _setup_done = true

  local group = vim.api.nvim_create_augroup("NvimCoreTreeSetup", { clear = true })

  vim.api.nvim_create_autocmd("StdinReadPre", {
    group = group,
    callback = function()
      _started_with_stdin = true
    end,
  })

  vim.api.nvim_create_autocmd("VimEnter", {
    group = group,
    nested = true,
    callback = function()
      if should_auto_open() then
        M.open()
      end
    end,
  })
end

return M
