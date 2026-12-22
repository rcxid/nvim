local map = vim.keymap.set
local core = require("nvim_core")
local settings = core.settings

local function comment_current_line()
  core.comment.toggle_current_line()
end

local function comment_visual_selection()
  -- Exit visual mode first so '< and '> marks reflect the latest selection.
  local esc = vim.api.nvim_replace_termcodes("<Esc>", true, false, true)
  vim.api.nvim_feedkeys(esc, "nx", false)
  core.comment.toggle_visual_selection()
end

local function comment_toggle_action()
  local mode = vim.fn.mode()
  if mode == "v" or mode == "V" or mode == "\22" then
    comment_visual_selection()
  else
    comment_current_line()
  end
end

-- Register schema-driven actions and bind keymaps from settings.toml + defaults.
settings.register_action("comment.toggle_line", comment_toggle_action)
settings.register_action("tree.toggle", function()
  core.tree.toggle()
end)
settings.register_action("scratch.new", function()
  core.scratch.new_file()
end)
settings.register_action("scratch.list", function()
  core.scratch.toggle_list()
end)
settings.register_action("finder.files", function()
  core.finder.find_files()
end)
settings.register_action("finder.grep", function()
  core.finder.live_grep()
end)
settings.register_action("terminal.toggle", function()
  core.terminal.toggle()
end)
settings.register_action("terminal.toggle_float", function()
  core.terminal.toggle_float()
end)
settings.register_action("terminal.toggle_bottom", function()
  core.terminal.toggle_bottom()
end)
settings.reload()

-- Fallback Vim-style mappings & user commands.
map("n", "gcc", comment_current_line, { desc = "Toggle comment (current line, Rust)" })
map("x", "gc", comment_visual_selection, { desc = "Toggle comment (visual selection, Rust)" })

vim.api.nvim_create_user_command("NvimCoreComment", function(opts)
  core.comment.toggle_range(opts.line1, opts.line2)
end, { range = true, desc = "Toggle line comments using nvim_core" })

vim.api.nvim_create_user_command("NvimCoreReloadSettings", function()
  settings.reload()
  vim.notify("nvim_core: settings reloaded from " .. settings.config_path())
end, { desc = "Reload nvim_core settings.toml and reapply keymaps" })

vim.api.nvim_create_user_command("NvimCoreSettings", function()
  core.settings_ui.toggle()
end, { desc = "Open nvim_core Settings UI" })

vim.api.nvim_create_user_command("NvimCoreTree", function()
  core.tree.toggle()
end, { desc = "Toggle nvim_core project file tree" })

vim.api.nvim_create_user_command("NvimCoreScratchNew", function()
  core.scratch.new_file()
end, { desc = "Create a new persistent scratch file" })

vim.api.nvim_create_user_command("NvimCoreScratchList", function()
  core.scratch.toggle_list()
end, { desc = "Toggle scratch file list and preview UI" })

vim.api.nvim_create_user_command("NvimCoreFinderFiles", function()
  core.finder.find_files()
end, { desc = "Open nvim_core fuzzy file finder" })

vim.api.nvim_create_user_command("NvimCoreFinderGrep", function()
  core.finder.live_grep()
end, { desc = "Open nvim_core live grep content search" })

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
