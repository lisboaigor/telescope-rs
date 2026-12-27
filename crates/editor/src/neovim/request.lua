local path, method, params = a[1], a[2], a[3]
local client, buffer, filetype = server_of(path)
if not client then
  return "null"
end
if method == "" then
  return vim.json.encode({ encoding = client.offset_encoding })
end
if not client:supports_method(method) then
  return vim.json.encode({ error = "the server of the editor does not support " .. method })
end

local answers = _G.telescope_rs or { last = 0 }
_G.telescope_rs = answers
answers.last = answers.last + 1
local id = answers.last

-- A file that the editor does not have open is opened in the server only while it answers.
local document = { uri = vim.uri_from_fname(path) }
if not buffer then
  local file = io.open(path, "rb")
  if not file then
    return vim.json.encode({ error = path .. " cannot be read" })
  end
  local text = file:read("*a")
  file:close()
  client:notify("textDocument/didOpen", {
    textDocument = { uri = document.uri, languageId = filetype, version = 0, text = text },
  })
end
local function close()
  if not buffer and not buffer_of(path) then
    client:notify("textDocument/didClose", { textDocument = document })
  end
end

local sent = client:request(method, vim.json.decode(params), function(err, result)
  close()
  if err then
    answers[id] = vim.json.encode({ error = err.message or tostring(err) })
  else
    answers[id] = vim.json.encode({ result = result == nil and vim.NIL or result })
  end
end, buffer or 0)
if not sent then
  close()
  return vim.json.encode({ error = "the server of the editor is gone" })
end
return vim.json.encode({ id = id })
