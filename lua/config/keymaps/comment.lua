local core = require("nvim_core")
local settings = core.settings
local map = vim.keymap.set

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

settings.register_action("comment.toggle_line", comment_toggle_action)

map("n", "gcc", comment_current_line, { desc = "Toggle comment (current line, Rust)" })
map("x", "gc", comment_visual_selection, { desc = "Toggle comment (visual selection, Rust)" })

vim.api.nvim_create_user_command("NvimCoreComment", function(opts)
  core.comment.toggle_range(opts.line1, opts.line2)
end, { range = true, desc = "Toggle line comments using nvim_core" })
