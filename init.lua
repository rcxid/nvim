-- Neovim configuration entry point (zero third-party plugins).

vim.g.mapleader = " "
vim.g.maplocalleader = " "

require("config.options")
require("config.lsp").setup()

local core = require("nvim_core")
core.settings.reload()
core.theme.setup()
core.tabline.setup()
core.dock.setup()
core.session.setup()
core.tree.setup()
core.treesitter.setup()
core.accel_jk.setup()
core.autopairs.setup()
core.crates.setup()
core.git.setup()
core.im.setup()
core.indent_line.setup()
core.color.setup()
core.todo.setup()
core.outline.setup()
core.which_key.setup()

