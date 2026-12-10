local engine = require("engine")
local forms = require("forms")
local list = require("list")
local ui = flux.ui

function main()
    return ui.view {
        -- The watcher starts with the screen so the timer rings after the launcher closes.
        init = function(self) engine.watch(self) end,
        -- Once created, the screen turns into Manage Timers with the new timer marked, so the launcher stays open.
        render = function()
            return forms.new_timer(function(t) flux.navigation.replace(list.view { id = t.id, text = "Started" }) end)
        end,
    }
end
