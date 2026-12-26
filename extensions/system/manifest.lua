return {
    name = "system",
    title = "System",
    description = "Lock the screen, sleep, log out, restart or shut down",
    version = "1.0.0",
    api_version = 1,

    commands = {
        { name = "power", title = "Power Menu", description = "Lock, sleep, log out, restart or shut down", icon = "circle-power", mode = "view" },
        { name = "lock", title = "Lock Screen", description = "Lock the screen", icon = "lock", mode = "no-view" },
        { name = "sleep", title = "Sleep", description = "Lock the screen and suspend the computer", icon = "moon", mode = "no-view" },
        { name = "logout", title = "Log Out", description = "End the session", icon = "log-out", mode = "no-view",
          confirm = { title = "Log out?", message = "The session ends and open programs are closed." } },
        { name = "restart", title = "Restart", description = "Restart the computer", icon = "rotate-cw", mode = "no-view",
          confirm = { title = "Restart the computer?", message = "Open programs are closed." } },
        { name = "shutdown", title = "Shut Down", description = "Turn the computer off", icon = "power", mode = "no-view",
          confirm = { title = "Shut down the computer?", message = "Open programs are closed." } },
    },
    -- process.execute: runs hyprlock and hyprctl (Hyprland), loginctl (lock and log out elsewhere) and systemctl, and only
    -- those. They are unconfined: they have to reach the Wayland and Hyprland sockets and the systemd/logind buses of the
    -- desktop session, which the sandbox hides.
    permissions = { "process.execute" },
    grants = {
        exec = { "hyprlock", "hyprctl", "loginctl", "systemctl" },
        exec_unconfined = { "hyprlock", "hyprctl", "loginctl", "systemctl" },
    },
}
