-- Zed One Dark-inspired colorscheme using the strongly-typed theme API.

local theme = require("config.theme")

theme.apply({
  name = "nvim_core",
  background = "dark",
  palette = {
    bg = "#1e2127",
    bg_alt = "#181a1f",
    bg_float = "#21252b",
    bg_line = "#242830",
    bg_sel = "#2f3542",
    bg_search = "#3e4452",
    border = "#3b4048",

    fg = "#dce0e5",
    fg_dim = "#adb4be",
    fg_muted = "#636a76",
    comment = "#5d636f",

    red = "#e06c75",
    green = "#a1c181",
    yellow = "#e5c07b",
    blue = "#73ade9",
    purple = "#c678dd",
    cyan = "#56b6c2",
    orange = "#d19a66",
    accent = "#73ade9",

    diff_add_bg = "#243026",
    diff_change_bg = "#302c22",
    diff_delete_bg = "#332224",
    diff_text_bg = "#3d3728",

    identifier = "#e06c75",
    var_builtin = "#e06c75",
    member = "#e06c75",
    label = "#e06c75",
  },
  overrides = {
    Search = { fg = "#1e2127", bg = "#e5c07b" },
    MatchParen = { fg = "#73ade9", bg = "#3e4452", bold = true },
    PmenuSel = { fg = "#dce0e5", bg = "#2f3542", bold = true },
    Directory = { fg = "#73ade9" },
    Title = { fg = "#73ade9", bold = true },
  },
})
