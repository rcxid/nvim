local core = require("nvim_core")
local settings = core.settings

settings.register_action("finder.files", function()
  core.finder.find_files()
end)
settings.register_action("finder.grep", function()
  core.finder.live_grep()
end)

vim.api.nvim_create_user_command("NvimCoreFinderFiles", function()
  core.finder.find_files()
end, { desc = "Open nvim_core fuzzy file finder" })

vim.api.nvim_create_user_command("NvimCoreFinderGrep", function()
  core.finder.live_grep()
end, { desc = "Open nvim_core live grep content search" })
