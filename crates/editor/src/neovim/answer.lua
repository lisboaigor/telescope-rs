local answers = _G.tscope or {}
local answer = answers[a[1]]
answers[a[1]] = nil
return answer or ""
