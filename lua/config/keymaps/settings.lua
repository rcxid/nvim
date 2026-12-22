local core = require("nvim_core")
local settings = core.settings

vim.api.nvim_create_user_command("NvimCoreReloadSettings", function()
  settings.reload()
  vim.notify("nvim_core: settings reloaded from " .. settings.config_path())
end, { desc = "Reload nvim_core settings.toml and reapply keymaps" })

vim.api.nvim_create_user_command("NvimCoreSettings", function()
  core.settings_ui.toggle()
end, { desc = "Open nvim_core Settings UI" })
