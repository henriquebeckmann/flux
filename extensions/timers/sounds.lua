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

--- Plays without blocking. "none" and unknown values are silent. With `exclusive` it first cuts the previous
--- preview, so sounds never pile up on top of each other.
function M.play(value, exclusive)
    local file = M.file(value)
    if exclusive then M.stop() end
    if not file then return end
    local pid = flux.process.spawn("paplay", { file })
    if exclusive then current = pid end
end

return M
