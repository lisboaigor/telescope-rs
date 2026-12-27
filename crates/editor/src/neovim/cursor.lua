local window = file_window()
local name = window and vim.api.nvim_buf_get_name(vim.api.nvim_win_get_buf(window))
if not name or name == "" then
  return "null"
end
local cursor = vim.api.nvim_win_get_cursor(window)
return vim.json.encode({ name, cursor[1], cursor[2] + 1 })
