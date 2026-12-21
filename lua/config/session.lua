-- Per-directory session manager built on Neovim's :mksession! / :source.

local settings = require("config.settings")

local M = {}

local _started_with_stdin = false
local _setup_done = false
local _touched_session = false

local function core_session()
  return require("nvim_core").session
end

function M.sessions_dir()
  return vim.fs.joinpath(vim.fn.stdpath("data"), "nvim_core", "sessions")
end

---@param cwd? string
function M.session_path(cwd)
  local dir = cwd or vim.fn.getcwd()
  local fname = core_session().file_name(dir)
  return vim.fs.joinpath(M.sessions_dir(), fname)
end

local function count_real_file_buffers()
  local count = 0
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    local bo = vim.bo[buf]
    if bo.buflisted and bo.buftype == "" then
      local name = vim.api.nvim_buf_get_name(buf)
      if name ~= "" and vim.fn.filereadable(name) == 1 then
        count = count + 1
      end
    end
  end
  return count
end

local function close_floating_windows()
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    local cfg = vim.api.nvim_win_get_config(win)
    if cfg.relative and cfg.relative ~= "" then
      pcall(vim.api.nvim_win_close, win, true)
    end
  end
end

local function should_auto_restore()
  if not settings.get("session", "auto_restore") then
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

---@param opts? { force?: boolean, cwd?: string }
---@return boolean saved
function M.save(opts)
  opts = opts or {}
  local min_buffers = settings.get("session", "min_buffers")
  if type(min_buffers) ~= "number" or min_buffers < 1 then
    min_buffers = 1
  end

  if not opts.force and count_real_file_buffers() < min_buffers then
    if _touched_session then
      M.delete({ cwd = opts.cwd })
    end
    return false
  end

  close_floating_windows()

  local path = M.session_path(opts.cwd)
  vim.fn.mkdir(vim.fn.fnamemodify(path, ":h"), "p")

  local prev_opt = vim.o.sessionoptions
  vim.o.sessionoptions = "buffers,curdir,folds,tabpages,winsize,winpos"
  local ok, err = pcall(function()
    vim.cmd("silent! mksession! " .. vim.fn.fnameescape(path))
  end)
  vim.o.sessionoptions = prev_opt

  if not ok then
    vim.notify("nvim_core: failed to save session: " .. tostring(err), vim.log.levels.WARN)
    return false
  end
  _touched_session = true
  return true
end

---@param opts? { cwd?: string, silent?: boolean }
---@return boolean restored
function M.restore(opts)
  opts = opts or {}
  local path = M.session_path(opts.cwd)
  if vim.fn.filereadable(path) ~= 1 then
    if not opts.silent then
      vim.notify("nvim_core: no saved session for current directory", vim.log.levels.INFO)
    end
    return false
  end

  local ok, err = pcall(function()
    vim.cmd("silent! source " .. vim.fn.fnameescape(path))
  end)
  if not ok then
    vim.notify("nvim_core: failed to restore session: " .. tostring(err), vim.log.levels.WARN)
    return false
  end
  _touched_session = true
  return true
end

---@param opts? { cwd?: string }
---@return boolean deleted
function M.delete(opts)
  opts = opts or {}
  local path = M.session_path(opts.cwd)
  if vim.fn.filereadable(path) ~= 1 then
    return false
  end
  local deleted = vim.fn.delete(path) == 0
  if deleted then
    _touched_session = false
  end
  return deleted
end

function M.setup()
  if _setup_done then
    return
  end
  _setup_done = true

  local group = vim.api.nvim_create_augroup("NvimCoreSession", { clear = true })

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
      if should_auto_restore() then
        M.restore({ silent = true })
      end
    end,
  })

  vim.api.nvim_create_autocmd("BufDelete", {
    group = group,
    callback = function(ev)
      local bo = vim.bo[ev.buf]
      local name = vim.api.nvim_buf_get_name(ev.buf)
      if bo.buftype == "" and name ~= "" then
        _touched_session = true
      end
    end,
  })

  vim.api.nvim_create_autocmd("VimLeavePre", {
    group = group,
    callback = function()
      if settings.get("session", "auto_save") then
        M.save()
      end
    end,
  })

  vim.api.nvim_create_user_command("NvimCoreSessionSave", function()
    if M.save({ force = true }) then
      vim.notify("nvim_core: session saved to " .. M.session_path())
    end
  end, { desc = "Save current directory session" })

  vim.api.nvim_create_user_command("NvimCoreSessionRestore", function()
    M.restore({ silent = false })
  end, { desc = "Restore current directory session" })

  vim.api.nvim_create_user_command("NvimCoreSessionDelete", function()
    if M.delete() then
      vim.notify("nvim_core: session deleted")
    else
      vim.notify("nvim_core: no saved session to delete", vim.log.levels.INFO)
    end
  end, { desc = "Delete current directory session" })
end

return M
