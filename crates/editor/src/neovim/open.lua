local path, line, column = a[1], a[2], a[3]
local window = file_window()
if window then
  vim.api.nvim_set_current_win(window)
else
  -- Only terminals: the explorer keeps all of its room.
  vim.cmd("tabnew")
end
vim.cmd("stopinsert")
vim.cmd("drop " .. vim.fn.fnameescape(path))
vim.fn.cursor(line, column)
vim.cmd("normal! zvzz")
return ""
