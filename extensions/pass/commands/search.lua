local store = require("store")
local pass = require("pass")
local ui = flux.ui

local DEFAULT_CLEAR_SECONDS = 45

--- Puts the secret on the clipboard (marked sensitive, cleared later). Newlines are dropped.
local function copy(value)
    local seconds = tonumber(flux.preferences.get("clear_after")) or DEFAULT_CLEAR_SECONDS
    flux.clipboard.setText((value:gsub("\n", "")), { sensitive = true, clear_after = seconds })
end

--- Closes the launcher first, so the passphrase prompt of gpg is not hidden behind it, then works on in
--- the background (`self:detach` outlives the screen). Nothing is shown afterwards: a failure is logged.
local function copy_later(self, what, get)
    self:detach(function()
        local value, err = get()
        if value then copy(value) else flux.logger.error(what .. ": " .. tostring(err)) end
    end)
    flux.ui.close()
end

--- What to copy from one entry: password, OTP code, or any `key: value` line.
local function fields_view(name, entry)
    local items = { ui.List.Item {
        key = "password", title = "password", icon = "key",
        actions = { ui.Action { title = "Copy", on_action = function() copy(entry.password); flux.ui.close() end } },
    } }
    if entry.has_otp then
        items[#items + 1] = ui.List.Item {
            key = "otp", title = "otp", icon = "clock",
            actions = { ui.Action { title = "Copy code", on_action = function()
                local code, err = pass.otp(name)
                if code then copy(code); flux.ui.close() else flux.logger.error(err) end
            end } },
        }
    end
    for _, f in ipairs(entry.fields) do
        items[#items + 1] = ui.List.Item {
            key = "field:" .. f.name, title = f.name, icon = "text",
            actions = { ui.Action { title = "Copy", on_action = function() copy(f.value); flux.ui.close() end } },
        }
    end
    return ui.view {
        render = function()
            return ui.List { search_bar_placeholder = "Field of " .. name .. "…", ui.List.Section { key = "fields", items = items } }
        end,
    }
end

function main()
    local dir = flux.filesystem.join(flux.filesystem.home(), ".password-store")
    return ui.view {
        state = { names = store.list(dir), error = nil, unlocking = nil },

        render = function(self)
            local items = {}
            local folders, folder_options = {}, {}
            for _, name in ipairs(self.state.names) do
                -- The top-level folder of the store is what the header filter narrows by.
                local folder = name:match("^([^/]+)/")
                if folder and not folders[folder] then
                    folders[folder] = true
                    folder_options[#folder_options + 1] = { value = folder, title = folder }
                end
                local parent = flux.filesystem.dirname(name)
                items[#items + 1] = ui.List.Item {
                    key = name, title = flux.filesystem.basename(name), subtitle = parent ~= "." and parent or nil,
                    icon = "key", keywords = { name }, group = folder,
                    actions = {
                        -- Closes the launcher, lets gpg ask for the passphrase, then copies the password.
                        ui.Action { title = "Copy password", on_action = function()
                            copy_later(self, name, function()
                                local content, err = pass.show(name)
                                if not content then return nil, err end
                                return store.parse(content).password
                            end)
                        end },
                        ui.Action { title = "Copy OTP code", shortcut = "ctrl+o", on_action = function()
                            copy_later(self, name, function() return pass.otp(name) end)
                        end },
                        -- Needs the launcher to stay open to list what the entry holds.
                        ui.Action { title = "Choose field…", shortcut = "ctrl+shift+f", on_action = function()
                            self:set { unlocking = name, error = nil }
                            local content, err = pass.show(name)
                            self:set { unlocking = nil }
                            if not content then self:set { error = err }; return end
                            self:push(fields_view(name, store.parse(content)))
                        end },
                    },
                }
            end
            return ui.List {
                is_loading = self.state.unlocking ~= nil,
                pinnable = true,
                filter = #folder_options > 0 and { all_label = "All Folders", options = folder_options } or nil,
                search_bar_placeholder = "Search passwords…",
                ui.List.Section { key = "entries", title = self.state.error or (self.state.unlocking and ("Unlocking %s… enter your passphrase if asked"):format(self.state.unlocking)) or ("%d entries"):format(#items), items = items },
                ui.List.EmptyView { title = self.state.error or "No entries in ~/.password-store", icon = self.state.error and "warning" or "key" },
            }
        end,
    }
end
