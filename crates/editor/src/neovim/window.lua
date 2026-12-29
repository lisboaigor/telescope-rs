local function holds_files(window)
  return window ~= 0
    and vim.bo[vim.api.nvim_win_get_buf(window)].buftype == ""
    and vim.api.nvim_win_get_config(window).relative == ""
end

-- The one in use, the one before, another of this tab, that of the tab before, or any other.
local function file_window()
  local windows = { vim.api.nvim_get_current_win(), vim.fn.win_getid(vim.fn.winnr("#")) }
  vim.list_extend(windows, vim.api.nvim_tabpage_list_wins(0))
  local tab = vim.api.nvim_list_tabpages()[vim.fn.tabpagenr("#")]
  if tab then
    table.insert(windows, vim.api.nvim_tabpage_get_win(tab))
  end
  vim.list_extend(windows, vim.api.nvim_list_wins())
  for _, window in ipairs(windows) do
    if holds_files(window) then
      return window
    end
  end
end
