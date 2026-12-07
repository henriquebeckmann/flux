local system = require("actions")
local ui = flux.ui

--- One list with every system action; the ones that end the session ask first (the action's `confirm`).
function main()
    return ui.view {
        render = function()
            local items = {}
            for _, e in ipairs(system.menu) do
                items[#items + 1] = ui.List.Item {
                    key = e.key,
                    title = e.title,
                    subtitle = e.subtitle,
                    icon = e.icon,
                    actions = {
                        ui.Action {
                            title = e.title,
                            style = e.confirm and "destructive" or nil,
                            confirm = e.confirm,
                            on_action = system.command(e.key),
                        },
                    },
                }
            end
            return ui.List {
                search_bar_placeholder = "Lock, sleep, log out, restart or shut down…",
                ui.List.Section { key = "power", items = items },
            }
        end,
    }
end
