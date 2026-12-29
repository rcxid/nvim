-- Minimal native LSP configuration (NVIM v0.13+, zero third-party plugins).

local M = {}

local _setup_done = false

local function configure_servers()
  local servers = {
    {
      name = "rust_analyzer",
      bin = "rust-analyzer",
      config = {
        cmd = { "rust-analyzer" },
        filetypes = { "rust" },
        root_markers = { "Cargo.toml", ".git" },
        settings = {
          ["rust-analyzer"] = {
            rustfmt = {
              extraArgs = { "+nightly" },
            },
          },
        },
      },
    },
    {
      name = "lua_ls",
      bin = "lua-language-server",
      config = {
        cmd = { "lua-language-server" },
        filetypes = { "lua" },
        root_markers = { ".luarc.json", ".luarc.jsonc", ".git" },
        settings = {
          Lua = {
            runtime = { version = "LuaJIT" },
            diagnostics = { globals = { "vim" } },
            workspace = {
              checkThirdParty = false,
              library = { vim.env.VIMRUNTIME },
            },
          },
        },
      },
    },
  }

  local enabled = {}
  for _, srv in ipairs(servers) do
    vim.lsp.config(srv.name, srv.config)
    if vim.fn.executable(srv.bin) == 1 then
      table.insert(enabled, srv.name)
    end
  end

  if #enabled > 0 then
    vim.lsp.enable(enabled)
  end
  return enabled
end

function M.setup()
  if _setup_done then
    return
  end
  _setup_done = true

  vim.opt.completeopt = { "menu", "menuone", "noinsert", "fuzzy" }

  vim.diagnostic.config({
    virtual_text = true,
    severity_sort = true,
  })

  local group = vim.api.nvim_create_augroup("NvimCoreLsp", { clear = true })
  vim.api.nvim_create_autocmd("LspAttach", {
    group = group,
    callback = function(ev)
      local client = vim.lsp.get_client_by_id(ev.data.client_id)
      if client and client:supports_method("textDocument/completion") then
        vim.lsp.completion.enable(true, client.id, ev.buf, { autotrigger = true })
      end

      local opts = { buffer = ev.buf, silent = true }
      vim.keymap.set("n", "gd", vim.lsp.buf.definition, opts)
      vim.keymap.set("n", "gD", vim.lsp.buf.declaration, opts)
      vim.keymap.set("n", "<leader>lf", function()
        vim.lsp.buf.format({ async = true })
      end, vim.tbl_extend("force", opts, { desc = "[LSP] Format" }))
      vim.keymap.set(
        "n",
        "<leader>ld",
        vim.diagnostic.open_float,
        vim.tbl_extend("force", opts, { desc = "[LSP] Diagnostics" })
      )
    end,
  })

  configure_servers()
end

return M
