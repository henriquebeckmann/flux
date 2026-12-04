--- Thin wrapper over the `pass` command. Failures come back as `nil, message`.
local M = {}

-- gpg may have to ask for the passphrase in a pinentry window first.
local TIMEOUT_SECONDS = 120

local function run(args)
    local ok, res = pcall(flux.process.exec, "pass", args, { timeout = TIMEOUT_SECONDS })
    if not ok then return nil, tostring(res) end
    if not res.success then
        local why = res.stderr:gsub("%s+$", "")
        return nil, why ~= "" and why or "pass failed"
    end
    return (res.stdout:gsub("\n$", ""))
end

function M.show(entry)
    return run { "show", entry }
end

function M.otp(entry)
    local code = run { "otp", "code", entry }
    if not code or code == "" then return nil, "Failed to generate OTP code (is pass-otp installed?)" end
    return code
end

return M
