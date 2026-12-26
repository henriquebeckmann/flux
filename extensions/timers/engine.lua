--- Fires the alert when a timer ends. One watcher per worker: it is detached from any screen, so it keeps
--- running after the launcher closes. It re-reads the storage every second, so timers started or changed
--- by any command (or restored after a daemon restart, the first time a command runs) are all seen.
local store = require("store")
local sounds = require("sounds")

local M = {}

local watching = false

function M.alert(t)
    -- pcall: without notify-send (libnotify) the sound still plays and the timer is still marked as fired
    pcall(flux.process.spawn, "notify-send", { "-a", "Flux Timers", "-i", "alarm-symbolic", t.name, "Time is up (" .. store.label(t.duration) .. ")" })
    sounds.play(t.sound or flux.preferences.get("sound"))
end

--- Fires every timer that has ended and not been alerted yet. Returns how many rang.
function M.check()
    local rang = 0
    local list = store.timers()
    local now = os.time()
    for _, t in ipairs(list) do
        if not t.fired and not t.paused_left and t.ends_at <= now then
            t.fired = true
            t.ringing = flux.preferences.get("ring") == true
            M.alert(t)
            rang = rang + 1
        end
    end
    if rang > 0 then store.save_timers(list) end
    return rang
end

--- While "ring continuously" is on, repeats the sound of timers that were not dismissed.
local function repeat_rings()
    for _, t in ipairs(store.timers()) do
        if t.ringing then sounds.play(t.sound or flux.preferences.get("sound")); return end
    end
end

function M.dismiss()
    local list = store.timers()
    for _, t in ipairs(list) do t.ringing = false end
    store.save_timers(list)
end

--- Starts the background watcher from a screen (`view:detach`). Safe to call again: only one runs.
function M.watch(view)
    M.check()
    if watching then return end
    watching = true
    view:detach(function()
        local tick = 0
        while true do
            M.check()
            tick = tick + 1
            if tick % 4 == 0 then repeat_rings() end
            flux.task.sleep(1)
        end
    end)
end

return M
