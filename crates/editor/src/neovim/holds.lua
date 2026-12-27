-- How much of the project this Neovim is on: a file of it open counts more than the folder.
local root = a[1]
local function inside(path)
  path = vim.uv.fs_realpath(path) or path
  return path == root or vim.startswith(path, root .. "/")
end

for _, buffer in ipairs(vim.api.nvim_list_bufs()) do
  local name = vim.api.nvim_buf_get_name(buffer)
  if vim.bo[buffer].buftype == "" and name ~= "" and vim.bo[buffer].buflisted and inside(name) then
    return "2"
  end
end
return inside(vim.fn.getcwd()) and "1" or "0"
