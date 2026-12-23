local core = require("nvim_core")

vim.api.nvim_create_user_command("NvimCoreFinderFiles", function()
  core.finder.find_files()
end, { desc = "Open nvim_core fuzzy file finder" })

vim.api.nvim_create_user_command("NvimCoreFinderGrep", function()
  core.finder.live_grep()
end, { desc = "Open nvim_core live grep content search" })
