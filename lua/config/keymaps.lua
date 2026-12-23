-- Fallback Vim-style mappings (plugin user commands and actions self-register in Rust).
require("config.keymaps.comment")

-- Apply all keymaps from settings.toml + schema defaults once nvim_core is initialized.
require("nvim_core").settings.reload()
