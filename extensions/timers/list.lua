local store = require("store")
local engine = require("engine")
local forms = require("forms")
local ui = flux.ui

local function default_sound() return flux.preferences.get("sound") or "alarm" end

local M = {}

--- The Manage Timers screen. `flash` = { id, text } marks one timer for a few seconds ("Started", "Renamed").
function M.view(flash)
    return ui.view {
        state = { now = os.time(), query = "", flash = flash and flash.id, flash_text = flash and flash.text, flash_at = os.time() },

        init = function(self)
            engine.watch(self)
            -- Clock for the countdowns of this screen; the alert itself comes from the detached watcher.
            self:task("tick", function()
                while true do
                    self:set { now = os.time() }
                    flux.task.sleep(1)
                end
            end)
        end,

        render = function(self)
            local now = self.state.now
            local running, presets = {}, {}

            for _, t in ipairs(store.timers()) do
                local left = store.left(t, now)
                local tag
                if self.state.flash == t.id and now - self.state.flash_at < 4 then tag = { text = self.state.flash_text, color = "blue" }
                elseif t.fired then tag = { text = "Finished!", color = "green" }
                elseif t.paused_left then tag = { text = "Paused", color = "gray" }
                else tag = { text = "Running", color = "orange" } end
                local actions = {}
                local restart = ui.Action {
                    title = "Restart Timer", shortcut = "ctrl+r",
                    on_action = function()
                        store.restart(t.id)
                        self:set { now = os.time(), flash = t.id, flash_text = "Restarted", flash_at = os.time() }
                    end,
                }
                if t.fired then actions[#actions + 1] = restart end
                if not t.fired then
                    actions[#actions + 1] = ui.Action {
                        title = t.paused_left and "Resume Timer" or "Pause Timer",
                        on_action = function() if t.paused_left then store.resume(t.id) else store.pause(t.id) end; self:set { now = os.time() } end,
                    }
                end
                if not t.fired then actions[#actions + 1] = restart end
                actions[#actions + 1] = ui.Action {
                    title = "Rename Timer",
                    on_action = function()
                        self:push(ui.view { render = function(form)
                            return forms.rename(t.name, function(name)
                                store.rename(t.id, name)
                                self:set { now = os.time(), flash = t.id, flash_text = "Renamed", flash_at = os.time() }
                                form:pop()
                            end)
                        end })
                    end,
                }
                actions[#actions + 1] = ui.Action {
                    title = t.fired and "Remove Timer" or "Stop Timer", style = "destructive",
                    on_action = function() store.remove(t.id); self:set { now = os.time() } end,
                }
                running[#running + 1] = ui.List.Item {
                    key = "run:" .. t.id, title = t.name, icon = "clock",
                    subtitle = store.clock(left) .. " left",
                    accessories = {
                        { text = store.clock(t.duration) .. " originally" },
                        { text = "Ends at " .. os.date("%Y-%m-%d %H:%M:%S", t.ends_at or now) },
                        { tag = tag },
                    },
                    actions = actions,
                }
            end

            running[#running + 1] = ui.List.Item {
                key = "new", title = "Create a new timer", subtitle = "Press Enter to start a timer", icon = "plus",
                actions = { ui.Action { title = "Create Timer", on_action = function()
                    self:push(ui.view { render = function(form) return forms.new_timer(function(t)
                    self:set { now = os.time(), flash = t.id, flash_text = "Started", flash_at = os.time() }
                    form:pop()
                end) end })
                end } },
            }

            local function start(name, duration, sound)
                return ui.Action { title = "Start Timer", on_action = function()
                    store.start(name, duration, sound or default_sound())
                    self:set { now = os.time() }
                end }
            end

            for _, p in ipairs(store.presets()) do
                presets[#presets + 1] = ui.List.Item {
                    key = "preset:" .. p.id, title = p.name, subtitle = store.clock(p.duration), icon = "clock",
                    actions = {
                        start(p.name, p.duration, p.sound),
                        ui.Action { title = "Delete Preset", style = "destructive",
                            confirm = { title = "Delete preset " .. p.name .. "?" },
                            on_action = function() store.remove_preset(p.id); self:set { now = os.time() } end },
                    },
                }
            end

            local builtin = {}
            for _, minutes in ipairs(store.DEFAULT_PRESETS) do
                builtin[#builtin + 1] = ui.List.Item {
                    key = "min:" .. minutes, title = ("%d Minute Timer"):format(minutes), subtitle = store.clock(minutes * 60), icon = "clock",
                    actions = { start(store.label(minutes * 60), minutes * 60) },
                }
            end

            -- Typing a number starts that many minutes ("90" -> "Start 90 Minute Timer").
            local typed = {}
            local minutes = tonumber(self.state.query)
            if minutes and minutes > 0 and minutes == math.floor(minutes) then
                typed[1] = ui.List.Item {
                    key = "typed", title = ("Start %d Minute Timer"):format(minutes), icon = "clock",
                    keywords = { self.state.query },
                    actions = { start(store.label(minutes * 60), minutes * 60) },
                }
            end

            local list_actions = {}
            for _, t in ipairs(store.timers()) do
                if t.fired then
                    list_actions[1] = ui.Action {
                        title = "Clear Finished Timers", style = "destructive", shortcut = "ctrl+shift+x",
                        confirm = { title = "Clear all finished timers?" },
                        on_action = function() store.clear_finished(); self:set { now = os.time() } end,
                    }
                    break
                end
            end

            return ui.List {
                search_bar_placeholder = "Search timers, or type minutes…",
                on_search_change = function(text) self:set { query = text } end,
                actions = list_actions,
                ui.List.Section { key = "typed", items = typed },
                ui.List.Section { key = "running", title = "Currently Running", items = running },
                ui.List.Section { key = "custom", title = "Custom Timers", items = presets },
                ui.List.Section { key = "presets", title = "Presets", items = builtin },
            }
        end,
    }
end

return M
