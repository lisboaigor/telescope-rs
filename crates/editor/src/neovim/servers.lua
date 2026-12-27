-- The language server that this Neovim already runs for a file, if it does.
local function buffer_of(path)
  for _, buffer in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(buffer) and vim.api.nvim_buf_get_name(buffer) == path then
      return buffer
    end
  end
end

local function reaches(client, path)
  local roots = { client.config.root_dir }
  for _, folder in ipairs(client.workspace_folders or {}) do
    table.insert(roots, vim.uri_to_fname(folder.uri))
  end
  for _, root in ipairs(roots) do
    if vim.startswith(path, root .. "/") then
      return true
    end
  end
  return false
end

local function reads(client, filetype)
  if client.config.filetypes then
    return vim.list_contains(client.config.filetypes, filetype)
  end
  for buffer in pairs(client.attached_buffers) do
    if vim.api.nvim_buf_is_valid(buffer) and vim.bo[buffer].filetype == filetype then
      return true
    end
  end
  return false
end

local function has_symbols(client)
  return client.initialized and client.server_capabilities.documentSymbolProvider
end

-- The client, the buffer if the file is in one that the client follows, and the type.
local function server_of(path)
  local buffer = buffer_of(path)
  if buffer then
    for _, client in ipairs(vim.lsp.get_clients({ bufnr = buffer })) do
      if has_symbols(client) then
        return client, buffer, vim.bo[buffer].filetype
      end
    end
  end
  local filetype = vim.filetype.match({ filename = path })
  for _, client in ipairs(vim.lsp.get_clients()) do
    if filetype and has_symbols(client) and reaches(client, path) and reads(client, filetype) then
      return client, nil, filetype
    end
  end
end
