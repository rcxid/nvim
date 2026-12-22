-- Neovim configuration entry point (zero third-party plugins).

vim.g.mapleader = " "
vim.g.maplocalleader = " "

require("config.options")
require("config.keymaps")
require("config.lsp").setup()
require("config.tabline").setup()
require("config.statusline").setup()
require("nvim_core").session.setup()
require("nvim_core").tree.setup()

