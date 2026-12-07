--- What each system command does. The ones that end the session or power the machine off ask first: that is
--- `confirm` in manifest.lua, answered in the launcher before the command starts.
local M = {}

--- Runs a command to the end; a failure is logged (the launcher is already gone by then).
local function run(cmd, args)
    local ok, res = pcall(flux.process.exec, cmd, args, { timeout = 30 })
    if not ok then flux.logger.error(tostring(res)); return end
    if not res.success then flux.logger.error(cmd .. " failed: " .. (res.stderr:gsub("%s+$", ""))) end
end

local actions = {
    lock = function() flux.process.spawn("hyprlock") end,
    -- lock first, so the screen is already locked when the machine wakes up
    sleep = function()
        flux.process.spawn("hyprlock")
        flux.task.sleep(1)
        run("systemctl", { "suspend" })
    end,
    logout = function() run("hyprctl", { "dispatch", "hl.dsp.exit()" }) end,
    restart = function() run("systemctl", { "reboot" }) end,
    -- -i: also when other users are logged in or a program inhibits it, as the old rofi menu did
    shutdown = function() run("systemctl", { "poweroff", "-i" }) end,
}

--- The entries of the Power menu, in order. Same text as the manifest `confirm` of the separate commands.
M.menu = {
    { key = "lock", title = "Lock Screen", subtitle = "Lock the screen", icon = "lock" },
    { key = "sleep", title = "Sleep", subtitle = "Lock the screen and suspend the computer", icon = "moon" },
    { key = "logout", title = "Log Out", subtitle = "End the session", icon = "log-out",
      confirm = { title = "Log out?", message = "The session ends and open programs are closed." } },
    { key = "restart", title = "Restart", subtitle = "Restart the computer", icon = "rotate-cw",
      confirm = { title = "Restart the computer?", message = "Open programs are closed." } },
    { key = "shutdown", title = "Shut Down", subtitle = "Turn the computer off", icon = "power",
      confirm = { title = "Shut down the computer?", message = "Open programs are closed." } },
}

--- The `main` of a command: closes the launcher first, then works on (sleep takes a moment and must not hold the screen).
function M.command(key)
    local action = actions[key]
    return function()
        flux.ui.close()
        action()
    end
end

return M
