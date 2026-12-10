--- One-shot commands (`Start 5 Minute Timer`, `Start Stopwatch`). They are views that act in `init` and close
--- at once: only a screen can start the detached watcher that rings after the launcher is gone.
local store = require("store")
local engine = require("engine")

local M = {}

local function one_shot(action)
    return function()
        return flux.ui.view {
            init = function(self)
                action()
                engine.watch(self)
                flux.ui.close()
            end,
            render = function() return flux.ui.List {} end,
        }
    end
end

function M.timer(minutes)
    return one_shot(function()
        store.start(store.label(minutes * 60), minutes * 60, flux.preferences.get("sound") or "alarm")
    end)
end

function M.stopwatch()
    return one_shot(function() store.start_stopwatch("Stopwatch " .. (#store.stopwatches() + 1)) end)
end

return M
