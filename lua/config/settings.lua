local M = {}

local _schemas = nil
local _overrides = {}
local _actions = {}
local _bound_keymaps = {}

local function core_settings()
  return require("nvim_core").settings
end

function M.config_path()
  return vim.fs.joinpath(vim.fn.stdpath("data"), "nvim_core", "settings.toml")
end

local function normalize_lhs_list(value)
  if type(value) == "string" then
    if value == "" then
      return {}
    end
    return { value }
  elseif type(value) == "table" then
    local out = {}
    for _, v in ipairs(value) do
      if type(v) == "string" and v ~= "" then
        table.insert(out, v)
      end
    end
    return out
  end
  return {}
end

local function deep_equal(a, b)
  if type(a) ~= type(b) then
    return false
  end
  if type(a) ~= "table" then
    return a == b
  end
  for k, v in pairs(a) do
    if not deep_equal(v, b[k]) then
      return false
    end
  end
  for k in pairs(b) do
    if a[k] == nil then
      return false
    end
  end
  return true
end

function M.schemas()
  if not _schemas then
    local raw = core_settings().schemas_json()
    _schemas = vim.json.decode(raw)
  end
  return _schemas
end

local function find_item(plugin_id, key)
  for _, spec in ipairs(M.schemas()) do
    if spec.id == plugin_id then
      for _, item in ipairs(spec.settings) do
        if item.key == key then
          return spec, item
        end
      end
    end
  end
  return nil, nil
end

function M.load()
  local path = M.config_path()
  local f = io.open(path, "r")
  if not f then
    _overrides = {}
    return _overrides
  end
  local content = f:read("*a")
  f:close()

  if not content or content:match("^%s*$") then
    _overrides = {}
    return _overrides
  end

  local ok_json, json = pcall(core_settings().toml_to_json, content)
  if not ok_json then
    vim.notify("nvim_core: failed to parse " .. path .. ": " .. tostring(json), vim.log.levels.WARN)
    _overrides = {}
    return _overrides
  end

  local ok_decode, decoded = pcall(vim.json.decode, json)
  if not ok_decode or type(decoded) ~= "table" then
    vim.notify("nvim_core: invalid decoded settings in " .. path, vim.log.levels.WARN)
    _overrides = {}
    return _overrides
  end

  _overrides = type(decoded.plugins) == "table" and decoded.plugins or {}
  return _overrides
end

function M.save()
  local sparse = {}
  for _, spec in ipairs(M.schemas()) do
    local plugin_ov = _overrides[spec.id]
    if type(plugin_ov) == "table" then
      for _, item in ipairs(spec.settings) do
        local v = plugin_ov[item.key]
        if v ~= nil and not deep_equal(v, item.default) then
          sparse[spec.id] = sparse[spec.id] or {}
          sparse[spec.id][item.key] = v
        end
      end
    end
  end

  local payload = { plugins = sparse }
  local json = vim.json.encode(payload)
  local toml_str = core_settings().json_to_toml(json)

  local path = M.config_path()
  vim.fn.mkdir(vim.fn.fnamemodify(path, ":h"), "p")

  local f, err = io.open(path, "w")
  if not f then
    error("nvim_core: failed to write " .. path .. ": " .. tostring(err))
  end
  f:write(toml_str)
  if not toml_str:match("\n$") then
    f:write("\n")
  end
  f:close()
  return path
end

function M.get(plugin_id, key)
  local plugin_ov = _overrides[plugin_id]
  if type(plugin_ov) == "table" and plugin_ov[key] ~= nil then
    return plugin_ov[key]
  end
  local _, item = find_item(plugin_id, key)
  if item then
    return item.default
  end
  return nil
end

function M.set(plugin_id, key, value, opts)
  opts = opts or {}
  local _, item = find_item(plugin_id, key)
  if not item then
    error("nvim_core: unknown setting " .. plugin_id .. "." .. key)
  end

  _overrides[plugin_id] = _overrides[plugin_id] or {}
  if deep_equal(value, item.default) then
    _overrides[plugin_id][key] = nil
  else
    _overrides[plugin_id][key] = value
  end

  if item.kind and item.kind.type == "keymap" then
    M.apply_keymaps()
  end

  if opts.save ~= false then
    M.save()
  end
end

function M.register_action(action_id, handler)
  _actions[action_id] = handler
end

function M.detect_conflicts()
  local seen = {}
  local conflicts = {}

  for _, spec in ipairs(M.schemas()) do
    for _, item in ipairs(spec.settings) do
      if item.kind and item.kind.type == "keymap" then
        local action_id = spec.id .. "." .. item.key
        local lhs_list = normalize_lhs_list(M.get(spec.id, item.key))
        for _, mode in ipairs(item.kind.modes or {}) do
          for _, lhs in ipairs(lhs_list) do
            local key = mode .. "\0" .. lhs
            if not seen[key] then
              seen[key] = { mode = mode, lhs = lhs, actions = { action_id } }
            else
              table.insert(seen[key].actions, action_id)
            end
          end
        end
      end
    end
  end

  for _, entry in pairs(seen) do
    if #entry.actions > 1 then
      table.insert(conflicts, entry)
    end
  end

  table.sort(conflicts, function(a, b)
    if a.mode ~= b.mode then
      return a.mode < b.mode
    end
    return a.lhs < b.lhs
  end)

  return conflicts
end

local function clear_bound_keymaps()
  for _, entry in ipairs(_bound_keymaps) do
    pcall(vim.keymap.del, entry.mode, entry.lhs)
  end
  _bound_keymaps = {}
end

function M.apply_keymaps()
  clear_bound_keymaps()

  local conflicts = M.detect_conflicts()
  for _, c in ipairs(conflicts) do
    vim.notify(
      string.format(
        "nvim_core: keymap conflict in mode '%s' for '%s': %s",
        c.mode,
        c.lhs,
        table.concat(c.actions, ", ")
      ),
      vim.log.levels.WARN
    )
  end

  for _, spec in ipairs(M.schemas()) do
    for _, item in ipairs(spec.settings) do
      if item.kind and item.kind.type == "keymap" then
        local action_id = spec.id .. "." .. item.key
        local handler = _actions[action_id]
        if handler then
          local lhs_list = normalize_lhs_list(M.get(spec.id, item.key))
          for _, mode in ipairs(item.kind.modes or {}) do
            for _, lhs in ipairs(lhs_list) do
              vim.keymap.set(mode, lhs, handler, { desc = item.label .. " (nvim_core)" })
              table.insert(_bound_keymaps, { mode = mode, lhs = lhs, action_id = action_id })
            end
          end
        end
      end
    end
  end
end

function M.reload()
  M.load()
  M.apply_keymaps()
end

return M
