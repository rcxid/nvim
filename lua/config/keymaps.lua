local map = vim.keymap.set

-- Lazy-load Rust-backed comment toggling on first use.
map("n", "gcc", function()
  require("config.comment").toggle_current_line()
end, { desc = "Toggle comment (current line, Rust)" })

map("x", "gc", function()
  -- Exit visual mode first so '< and '> marks reflect the latest selection.
  local esc = vim.api.nvim_replace_termcodes("<Esc>", true, false, true)
  vim.api.nvim_feedkeys(esc, "nx", false)
  require("config.comment").toggle_visual_selection()
end, { desc = "Toggle comment (visual selection, Rust)" })

vim.api.nvim_create_user_command("NvimCoreComment", function(opts)
  require("config.comment").toggle_range(opts.line1, opts.line2)
end, { range = true, desc = "Toggle line comments using nvim_core" })
