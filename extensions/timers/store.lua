--- Persistence in `flux.storage`: running timers, presets and stopwatches. Times are epoch seconds
--- (`os.time`), so everything survives the launcher closing and the daemon restarting.
local M = {}

M.DEFAULT_PRESETS = { 2, 5, 10, 15, 25, 30, 45, 60, 90 }

local function load(key) return flux.storage.get(key) or {} end

local function next_id()
    return ("%d-%d"):format(os.time(), math.random(100000, 999999))
end

--- "1:30:00" or "5:00" for a number of seconds.
function M.clock(seconds)
    seconds = math.max(0, math.floor(seconds))
    local h, m, s = seconds // 3600, (seconds % 3600) // 60, seconds % 60
    return ("%d:%02d:%02d"):format(h, m, s)
end

function M.timers() return load("timers") end
function M.save_timers(list) flux.storage.set("timers", list) end

--- Seconds left of a timer (frozen while paused).
function M.left(t, now)
    if t.paused_left then return t.paused_left end
    return math.max(0, t.ends_at - (now or os.time()))
end

function M.start(name, duration, sound)
    local list = M.timers()
    local t = { id = next_id(), name = name, duration = duration, ends_at = os.time() + duration, sound = sound }
    list[#list + 1] = t
    M.save_timers(list)
    return t
end

--- Applies `fn(timer)` to the timer with `id`; `fn` returns true to drop it. Returns the updated list.
function M.update(id, fn)
    local out = {}
    for _, t in ipairs(M.timers()) do
        if t.id ~= id or not fn(t) then out[#out + 1] = t end
    end
    M.save_timers(out)
    return out
end

function M.pause(id)
    M.update(id, function(t)
        if not t.paused_left and not t.fired then t.paused_left = M.left(t) end
    end)
end

function M.resume(id)
    M.update(id, function(t)
        if t.paused_left then t.ends_at = os.time() + t.paused_left; t.paused_left = nil end
    end)
end

function M.remove(id) M.update(id, function() return true end) end

--- Drops every timer that already rang. Returns how many were removed.
function M.clear_finished()
    local keep, removed = {}, 0
    for _, t in ipairs(M.timers()) do
        if t.fired then removed = removed + 1 else keep[#keep + 1] = t end
    end
    if removed > 0 then M.save_timers(keep) end
    return removed
end

--- Runs the timer again from its full duration (also clears the finished and ringing state).
function M.restart(id)
    M.update(id, function(t)
        t.ends_at = os.time() + t.duration
        t.paused_left, t.fired, t.ringing = nil, nil, nil
    end)
end

function M.rename(id, name) M.update(id, function(t) t.name = name end) end

function M.presets() return load("presets") end

function M.add_preset(name, duration, sound)
    local list = M.presets()
    list[#list + 1] = { id = next_id(), name = name, duration = duration, sound = sound }
    flux.storage.set("presets", list)
end

function M.remove_preset(id)
    local out = {}
    for _, p in ipairs(M.presets()) do if p.id ~= id then out[#out + 1] = p end end
    flux.storage.set("presets", out)
end

function M.stopwatches() return load("stopwatches") end
function M.save_stopwatches(list) flux.storage.set("stopwatches", list) end

--- Elapsed seconds of a stopwatch (frozen while paused).
function M.elapsed(w, now)
    if w.running then return w.base + ((now or os.time()) - w.started_at) end
    return w.base
end

function M.start_stopwatch(name)
    local list = M.stopwatches()
    list[#list + 1] = { id = next_id(), name = name, base = 0, started_at = os.time(), running = true }
    M.save_stopwatches(list)
end

function M.update_stopwatch(id, fn)
    local out = {}
    for _, w in ipairs(M.stopwatches()) do
        if w.id ~= id or not fn(w) then out[#out + 1] = w end
    end
    M.save_stopwatches(out)
end

function M.toggle_stopwatch(id)
    M.update_stopwatch(id, function(w)
        if w.running then w.base = M.elapsed(w); w.running = false
        else w.started_at = os.time(); w.running = true end
    end)
end

function M.reset_stopwatch(id)
    M.update_stopwatch(id, function(w) w.base = 0; w.started_at = os.time() end)
end

function M.remove_stopwatch(id) M.update_stopwatch(id, function() return true end) end

--- "90" -> 5400; accepts h/m/s parts. Returns nil when everything is zero.
function M.total(hours, minutes, seconds)
    local total = (tonumber(hours) or 0) * 3600 + (tonumber(minutes) or 0) * 60 + (tonumber(seconds) or 0)
    if total <= 0 then return nil end
    return math.floor(total)
end

--- "1h 30m", "5m", "45s" for a duration.
function M.label(seconds)
    local h, m, s = seconds // 3600, (seconds % 3600) // 60, seconds % 60
    local parts = {}
    if h > 0 then parts[#parts + 1] = h .. "h" end
    if m > 0 then parts[#parts + 1] = m .. "m" end
    if s > 0 then parts[#parts + 1] = s .. "s" end
    return table.concat(parts, " ")
end

return M
