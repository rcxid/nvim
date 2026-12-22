-- Register per-plugin actions, fallback keymaps, and user commands.
local modules = {
  "comment",
  "tree",
  "scratch",
  "finder",
  "terminal",
  "settings",
}

for _, name in ipairs(modules) do
  require("config.keymaps." .. name)
end

-- Apply all keymaps from settings.toml + schema defaults once every action is registered.
require("nvim_core").settings.reload()
