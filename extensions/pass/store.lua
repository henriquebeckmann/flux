--- The password store on disk and the layout of a `pass show` entry. No I/O except listing the folder.
local M = {}

--- Entry names (`mail/work`) of every `*.gpg` file under `dir`, sorted. Hidden folders (`.git`) are skipped.
function M.list(dir)
    local names = {}
    local function walk(path, prefix)
        local entries = flux.filesystem.list(path)
        for _, e in ipairs(entries or {}) do
            if e.is_dir then
                walk(e.path, prefix .. e.name .. "/")
            elseif e.name:sub(-4) == ".gpg" then
                names[#names + 1] = prefix .. e.name:sub(1, -5)
            end
        end
    end
    walk(dir, "")
    table.sort(names)
    return names
end

--- Splits what `pass show` printed: the first line is the password, `key: value` lines are fields,
--- and an `otpauth://` line means a code can be generated.
function M.parse(content)
    local lines = {}
    for line in (content .. "\n"):gmatch("(.-)\r?\n") do lines[#lines + 1] = line end
    local entry = { password = lines[1] or "", fields = {}, has_otp = false }
    for i, line in ipairs(lines) do
        if line:lower():match("^otpauth://") then entry.has_otp = true end
        if i > 1 and not line:lower():match("^otpauth:") then
            local key, value = line:match("^([%w_-]+):%s?(.*)$")
            if key then entry.fields[#entry.fields + 1] = { name = key, value = value } end
        end
    end
    return entry
end

return M
