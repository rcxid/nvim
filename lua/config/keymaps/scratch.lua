local core = require("nvim_core")
local settings = core.settings

settings.register_action("scratch.new", function()
  core.scratch.new_file()
end)
settings.register_action("scratch.list", function()
  core.scratch.toggle_list()
end)

vim.api.nvim_create_user_command("NvimCoreScratchNew", function()
  core.scratch.new_file()
end, { desc = "Create a new persistent scratch file" })

vim.api.nvim_create_user_command("NvimCoreScratchList", function()
  core.scratch.toggle_list()
end, { desc = "Toggle scratch file list and preview UI" })
