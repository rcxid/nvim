local core = require("nvim_core")
local settings = core.settings

settings.register_action("tree.toggle", function()
  core.tree.toggle()
end)

vim.api.nvim_create_user_command("NvimCoreTree", function()
  core.tree.toggle()
end, { desc = "Toggle nvim_core project file tree" })
