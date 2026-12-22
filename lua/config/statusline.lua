-- Thin wrapper delegating to the Rust `dock` plugin (`crates/plugins/dock`).

local M = {}

function M.setup()
  require("nvim_core").dock.setup()
end

function M.render()
  return require("nvim_core").dock.render()
end

function M.refresh_branch()
  require("nvim_core").dock.refresh_branch()
end

return M
