local core = require("nvim_core")

vim.api.nvim_create_user_command("NvimCoreTree", function()
  core.tree.toggle()
end, { desc = "Toggle nvim_core project file tree" })
