--- Form screens shared by the commands.
local store = require("store")
local sounds = require("sounds")
local ui = flux.ui

local M = {}

local function sound_options()
    local items = {}
    for _, s in ipairs(sounds.list) do
        items[#items + 1] = ui.Form.Dropdown.Item { value = s.value, title = s.title }
    end
    items[#items + 1] = ui.Form.Dropdown.Item { value = "none", title = "None (notification only)" }
    return items
end

--- Form element: hours, minutes, seconds, sound, name and "save as preset". `on_done` runs after the timer starts.
function M.new_timer(on_done)
            local dropdown = { id = "sound", title = "Sound", default_value = flux.preferences.get("sound") or "alarm" }
            for _, item in ipairs(sound_options()) do dropdown[#dropdown + 1] = item end
            return ui.Form {
                title = "Start Custom Timer",
                submit_title = "Start Custom Timer",
                validate = function(v)
                    if not store.total(v.hours, v.minutes, v.seconds) then
                        return { minutes = "Set a duration greater than zero" }
                    end
                end,
                on_submit = function(v)
                    local total = store.total(v.hours, v.minutes, v.seconds)
                    local name = (v.name and v.name ~= "") and v.name or store.label(total)
                    local t = store.start(name, total, v.sound)
                    if v.save then store.add_preset(name, total, v.sound) end
                    on_done(t)
                end,
                ui.Form.TextField { id = "hours", title = "Hours", format = "integer", min = 0, max = 99, default_value = "0" },
                ui.Form.TextField { id = "minutes", title = "Minutes", format = "integer", min = 0, max = 999, autofocus = true },
                ui.Form.TextField { id = "seconds", title = "Seconds", format = "integer", min = 0, max = 59, default_value = "0" },
                ui.Form.Dropdown(dropdown),
                ui.Form.TextField { id = "name", title = "Name", placeholder = "Optional" },
                ui.Form.Checkbox { id = "save", title = "Preset", label = "Save as preset" },
            }
end

--- Single-field screen to rename a timer or stopwatch.
function M.rename(current, on_save)
    return ui.Form {
        title = "Rename",
        submit_title = "Rename",
        on_submit = function(v) on_save(v.name) end,
        ui.Form.TextField { id = "name", title = "Name", default_value = current, required = true, autofocus = true },
    }
end

return M
