return {
    name = "timers",
    title = "Timers",
    description = "Countdown timers, presets and stopwatches with an alert when time is up",
    version = "1.0.0",
    api_version = 1,

    commands = {
        { name = "start-2", title = "Start 2 Minute Timer", description = "Set a countdown for 2 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-5", title = "Start 5 Minute Timer", description = "Set a countdown for 5 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-10", title = "Start 10 Minute Timer", description = "Set a countdown for 10 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-15", title = "Start 15 Minute Timer", description = "Set a countdown for 15 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-25", title = "Start 25 Minute Timer", description = "Set a countdown for 25 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-30", title = "Start 30 Minute Timer", description = "Set a countdown for 30 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-45", title = "Start 45 Minute Timer", description = "Set a countdown for 45 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-60", title = "Start 60 Minute Timer", description = "Set a countdown for 60 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "start-90", title = "Start 90 Minute Timer", description = "Set a countdown for 90 minutes.", icon = "timer", mode = "view", disabled_by_default = true },
        { name = "new", title = "Start Custom Timer", description = "Set a countdown for a custom amount of time.", icon = "hourglass", mode = "view" },
        { name = "timers", title = "Manage Timers", description = "View, start, or stop existing countdown timers.", icon = "timer", mode = "view" },
        { name = "start-stopwatch", title = "Start Stopwatch", description = "Start a stopwatch", icon = "clock", mode = "view" },
        { name = "stopwatches", title = "Manage Stopwatches", description = "View, start, or stop existing stopwatches.", icon = "clock", mode = "view" },
        { name = "dismiss", title = "Dismiss Ringing Timer", description = "Stop a ringing alert from a finished timer.", icon = "bell-off", mode = "no-view" },
        { name = "sounds", title = "Preview Alert Sounds", description = "Play samples of different alert sound effects.", icon = "bell", mode = "view" },
        { name = "stop", title = "Stop Running Timer", description = "Stop the running timer closest to completion.", icon = "timer-off", mode = "no-view" },
    },
    -- process.execute: notify-send shows the alert and paplay or pw-play plays a freedesktop sound (and only those).
    -- Both are unconfined: they need the D-Bus and audio sockets of the desktop session, which the sandbox hides.
    permissions = { "process.execute", "process.kill" },
    grants = { exec = { "notify-send", "paplay", "pw-play" }, exec_unconfined = { "notify-send", "paplay", "pw-play" }, kill = "own" },
}
