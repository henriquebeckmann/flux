local store = require("store")
local forms = require("forms")
local ui = flux.ui

function main()
    return ui.view {
        state = { now = os.time(), renamed = nil, renamed_at = 0 },

        init = function(self)
            self:task("tick", function()
                while true do
                    self:set { now = os.time() }
                    flux.task.sleep(1)
                end
            end)
        end,

        render = function(self)
            local now = self.state.now
            local items = {}
            for _, w in ipairs(store.stopwatches()) do
                items[#items + 1] = ui.List.Item {
                    key = "sw:" .. w.id, title = w.name, icon = "clock",
                    subtitle = store.clock(store.elapsed(w, now)) .. " elapsed",
                    accessories = { { tag = (self.state.renamed == w.id and now - self.state.renamed_at < 4) and { text = "Renamed", color = "blue" }
                        or w.running and { text = "Running", color = "green" } or { text = "Paused", color = "gray" } } },
                    actions = {
                        ui.Action { title = w.running and "Pause Stopwatch" or "Resume Stopwatch",
                            on_action = function() store.toggle_stopwatch(w.id); self:set { now = os.time() } end },
                        ui.Action { title = "Reset Stopwatch",
                            on_action = function() store.reset_stopwatch(w.id); self:set { now = os.time() } end },
                        ui.Action { title = "Rename Stopwatch", on_action = function()
                            self:push(ui.view { render = function(form)
                                return forms.rename(w.name, function(name)
                                    store.update_stopwatch(w.id, function(x) x.name = name end)
                                    self:set { now = os.time(), renamed = w.id, renamed_at = os.time() }
                                    form:pop()
                                end)
                            end })
                        end },
                        ui.Action { title = "Stop Stopwatch", style = "destructive",
                            on_action = function() store.remove_stopwatch(w.id); self:set { now = os.time() } end },
                    },
                }
            end
            items[#items + 1] = ui.List.Item {
                key = "new", title = "Create a new stopwatch", subtitle = "Press Enter to start a stopwatch", icon = "plus",
                actions = { ui.Action { title = "Start Stopwatch", on_action = function()
                    store.start_stopwatch("Stopwatch " .. (#store.stopwatches() + 1))
                    self:set { now = os.time() }
                end } },
            }
            return ui.List {
                search_bar_placeholder = "Search stopwatches…",
                ui.List.Section { key = "running", title = "Currently Running", items = items },
            }
        end,
    }
end
