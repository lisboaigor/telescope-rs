local answers = _G.telescope_rs or {}
local answer = answers[a[1]]
answers[a[1]] = nil
return answer or ""
