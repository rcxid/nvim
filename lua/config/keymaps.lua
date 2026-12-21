local map = vim.keymap.set

local function comment_current_line()
  require("config.comment").toggle_current_line()
end

local function comment_visual_selection()
  -- Exit visual mode first so '< and '> marks reflect the latest selection.
  local esc = vim.api.nvim_replace_termcodes("<Esc>", true, false, true)
  vim.api.nvim_feedkeys(esc, "nx", false)
  require("config.comment").toggle_visual_selection()
end

-- Lazy-load Rust-backed comment toggling on first use.
-- Map both <C-/> (CSI u / Kitty protocol) and <C-_> (legacy terminals encoding Ctrl+/).
for _, lhs in ipairs({ "<C-/>", "<C-_>" }) do
  map("n", lhs, comment_current_line, { desc = "Toggle comment (current line, Rust)" })
  map("x", lhs, comment_visual_selection, { desc = "Toggle comment (visual selection, Rust)" })
  map("i", lhs, comment_current_line, { desc = "Toggle comment (current line, Rust)" })
end

map("n", "gcc", comment_current_line, { desc = "Toggle comment (current line, Rust)" })
map("x", "gc", comment_visual_selection, { desc = "Toggle comment (visual selection, Rust)" })

vim.api.nvim_create_user_command("NvimCoreComment", function(opts)
  require("config.comment").toggle_range(opts.line1, opts.line2)
end, { range = true, desc = "Toggle line comments using nvim_core" })
