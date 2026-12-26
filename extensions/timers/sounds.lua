--- Alert sounds: the freedesktop theme files, so the extension ships no audio.
local M = {}

local DIR = "/usr/share/sounds/freedesktop/stereo/"

M.list = {
    { value = "alarm", title = "Alarm Clock", file = "alarm-clock-elapsed.oga" },
    { value = "bell", title = "Bell", file = "bell.oga" },
    { value = "complete", title = "Complete", file = "complete.oga" },
    { value = "message", title = "Message", file = "message-new-instant.oga" },
    { value = "phone", title = "Phone", file = "phone-incoming-call.oga" },
}

function M.file(value)
    for _, s in ipairs(M.list) do
        if s.value == value then return DIR .. s.file end
    end
end

local current -- pid of the sound the preview started last

--- Stops the sound the preview is playing, if it is still going.
function M.stop()
    if current then pcall(flux.process.kill, current, "TERM"); current = nil end
end

function M.current_pid() return current end

--- Players tried in order: paplay (PulseAudio, also with pipewire-pulse), then pw-play (PipeWire). Both are
--- optional dependencies, so a missing one is skipped and with neither the alert is silent instead of failing.
M.players = { "paplay", "pw-play" }

--- Plays without blocking. "none" and unknown values are silent. With `exclusive` it first cuts the previous
--- preview, so sounds never pile up on top of each other. Returns the pid, or nil when nothing could play.
function M.play(value, exclusive)
    local file = M.file(value)
    if exclusive then M.stop() end
    if not file then return end
    for _, player in ipairs(M.players) do
        local ok, pid = pcall(flux.process.spawn, player, { file })
        if ok then
            if exclusive then current = pid end
            return pid
        end
    end
    flux.logger.warn("no sound player: install paplay (libpulse) or pw-play (pipewire) to hear timer alerts")
end

return M
