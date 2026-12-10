local store = require("store")

--- Stops the running timer that ends first (paused and finished ones are left alone).
function main()
    local best
    for _, t in ipairs(store.timers()) do
        if not t.fired and not t.paused_left and (not best or t.ends_at < best.ends_at) then best = t end
    end
    if best then store.remove(best.id) end
end
