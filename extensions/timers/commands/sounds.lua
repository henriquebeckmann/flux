local sounds = require("sounds")
local ui = flux.ui

function main()
    return ui.view {
        render = function()
            local items = {}
            for _, s in ipairs(sounds.list) do
                items[#items + 1] = ui.List.Item {
                    key = s.value, title = s.title, icon = "bell",
                    actions = { ui.Action { title = "Play Sound", on_action = function() sounds.play(s.value, true) end } },
                }
            end
            return ui.List { search_bar_placeholder = "Search sounds…", ui.List.Section { key = "s", items = items } }
        end,
    }
end
