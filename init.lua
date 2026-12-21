-- Neovim configuration entry point (zero third-party plugins).

vim.g.mapleader = " "
vim.g.maplocalleader = " "

require("config.options")
require("config.keymaps")
require("config.session").setup()
