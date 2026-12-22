local core = require("nvim_core")
local settings = core.settings

settings.register_action("terminal.toggle", function()
  core.terminal.toggle()
end)
settings.register_action("terminal.toggle_float", function()
  core.terminal.toggle_float()
end)
settings.register_action("terminal.toggle_bottom", function()
  core.terminal.toggle_bottom()
end)

vim.api.nvim_create_user_command("NvimCoreTerminal", function()
  core.terminal.toggle()
end, { desc = "Toggle nvim_core terminal (default mode)" })

vim.api.nvim_create_user_command("NvimCoreTerminalNew", function(opts)
  local mode = opts.args ~= "" and opts.args or nil
  core.terminal.new(mode)
end, { nargs = "?", desc = "Create a new nvim_core terminal instance" })

vim.api.nvim_create_user_command("NvimCoreTerminalList", function()
  core.terminal.list()
end, { desc = "List and manage nvim_core terminal instances" })

vim.api.nvim_create_user_command("NvimCoreTerminalNext", function()
  core.terminal.next()
end, { desc = "Switch to next nvim_core terminal instance" })

vim.api.nvim_create_user_command("NvimCoreTerminalPrev", function()
  core.terminal.prev()
end, { desc = "Switch to previous nvim_core terminal instance" })

vim.api.nvim_create_user_command("NvimCoreTerminalClose", function()
  core.terminal.close()
end, { desc = "Close active nvim_core terminal instance (with confirmation)" })
