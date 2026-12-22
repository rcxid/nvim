-- Minimal native global statusline (zero third-party plugins).

local M = {}

local _cached_branch = nil
local _setup_done = false

local MODE_LABELS = {
  n = "NORMAL",
  no = "OP",
  nov = "OP",
  noV = "OP",
  ["no\22"] = "OP",
  niI = "NORMAL",
  niR = "NORMAL",
  niV = "NORMAL",
  nt = "NORMAL",
  v = "VISUAL",
  V = "V-LINE",
  ["\22"] = "V-BLOCK",
  s = "SELECT",
  S = "S-LINE",
  ["\19"] = "S-BLOCK",
  i = "INSERT",
  ic = "INSERT",
  ix = "INSERT",
  R = "REPLACE",
  Rc = "REPLACE",
  Rx = "REPLACE",
  Rv = "V-REPLACE",
  c = "COMMAND",
  cv = "EX",
  ce = "EX",
  r = "PROMPT",
  rm = "MORE",
  ["r?"] = "CONFIRM",
  ["!"] = "SHELL",
  t = "TERMINAL",
}

local function escape_statusline(text)
  return (text:gsub("%%", "%%%%"))
end

function M.refresh_branch()
  local ok, core = pcall(require, "nvim_core")
  if not ok or not core.git or not core.git.branch then
    _cached_branch = nil
    return
  end
  local branch = core.git.branch(vim.fn.getcwd())
  if type(branch) == "string" and branch ~= "" then
    _cached_branch = branch
  else
    _cached_branch = nil
  end
end

local function mode_label()
  local m = vim.api.nvim_get_mode().mode
  return MODE_LABELS[m] or m:upper()
end

local function file_part()
  local buf = vim.api.nvim_get_current_buf()
  local name = vim.api.nvim_buf_get_name(buf)
  local label
  if vim.bo[buf].filetype == "nvim_core_tree" then
    label = "[Tree]"
  elseif name == "" then
    label = "[No Name]"
  else
    label = vim.fn.fnamemodify(name, ":~:.")
  end

  local flags = {}
  if vim.bo[buf].modified then
    table.insert(flags, "+")
  end
  if vim.bo[buf].readonly or not vim.bo[buf].modifiable then
    if vim.bo[buf].filetype ~= "nvim_core_tree" then
      table.insert(flags, "RO")
    end
  end

  if #flags > 0 then
    return escape_statusline(label) .. " " .. table.concat(flags, " ")
  end
  return escape_statusline(label)
end

local function diagnostics_part()
  local counts = vim.diagnostic.count(0)
  local errs = counts[vim.diagnostic.severity.ERROR] or 0
  local warns = counts[vim.diagnostic.severity.WARN] or 0
  if errs == 0 and warns == 0 then
    return ""
  end

  local parts = {}
  if errs > 0 then
    table.insert(parts, "%#DiagnosticError#E:" .. tostring(errs))
  end
  if warns > 0 then
    table.insert(parts, "%#DiagnosticWarn#W:" .. tostring(warns))
  end
  return table.concat(parts, " ") .. "%#StatusLine#"
end

function M.render()
  local left = { " " .. mode_label() }
  if _cached_branch then
    table.insert(left, escape_statusline(_cached_branch))
  end
  table.insert(left, file_part())

  local right = {}
  local diag = diagnostics_part()
  if diag ~= "" then
    table.insert(right, diag)
  end
  local ft = vim.bo.filetype
  if ft ~= "" and ft ~= "nvim_core_tree" then
    table.insert(right, escape_statusline(ft))
  end
  table.insert(right, "%l:%c  %p%% ")

  return table.concat(left, " │ ") .. "%=" .. table.concat(right, " │ ")
end

function M.setup()
  if _setup_done then
    return
  end
  _setup_done = true

  vim.o.laststatus = 3
  vim.o.showmode = false
  vim.o.statusline = "%!v:lua.require('config.statusline').render()"

  local group = vim.api.nvim_create_augroup("NvimCoreStatusline", { clear = true })
  vim.api.nvim_create_autocmd({ "VimEnter", "DirChanged", "FocusGained", "BufWritePost" }, {
    group = group,
    callback = function()
      M.refresh_branch()
    end,
  })

  M.refresh_branch()
end

return M
