-- A language server inside of Neovim, to see what reaches it.
_G.seen = {}
local folder = vim.fn.expand("%:p:h")
vim.cmd("setfiletype rust")
vim.lsp.start({
  name = "fake",
  root_dir = folder,
  cmd = function()
    local closing = false
    return {
      request = function(method, params, callback)
        local result
        if method == "initialize" then
          result = { capabilities = { documentSymbolProvider = true, positionEncoding = "utf-16" } }
          callback(nil, result)
        else
          if method == "textDocument/documentSymbol" then
            table.insert(_G.seen, "symbols")
            result = { { name = vim.uri_to_fname(params.textDocument.uri) } }
          end
          vim.defer_fn(function()
            callback(nil, result)
          end, 80)
        end
        return true, 1
      end,
      notify = function(method)
        if method:find("^textDocument/did[OC]") then
          table.insert(_G.seen, method:sub(17))
        end
        return true
      end,
      is_closing = function()
        return closing
      end,
      terminate = function()
        closing = true
      end,
    }
  end,
})
