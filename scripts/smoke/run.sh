#!/bin/sh
# Smoke test of the launcher on whatever display server this shell points at (WAYLAND_DISPLAY or DISPLAY):
# the daemon starts, the window opens as the expected kind, show/hide work and the daemon keeps answering.
# CI runs it under headless sway (layer-shell) and Xvfb (pop-up); see docs/platforms.md.
#
#   scripts/smoke/run.sh layer-shell|pop-up
#
# It uses a throw-away XDG_DATA/CONFIG/STATE, refuses to run next to another daemon and quits only the one it started.
set -u
kind="${1:?usage: run.sh layer-shell|pop-up}"
here="$(cd "$(dirname "$0")/../.." && pwd)"
flux="${FLUX_BIN:-$here/target/debug/flux}"
tmp="$(mktemp -d)"
log="$tmp/daemon.log"
export XDG_DATA_HOME="$tmp/data" XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state" FLUX_EXTENSIONS_DIR="$here/extensions"

if "$flux" status > /dev/null 2>&1; then echo "a Flux daemon is already running on this session; quit it first (flux quit)" >&2; rm -rf "$tmp"; exit 4; fi
RUST_LOG=info "$flux" daemon > "$log" 2>&1 &
daemon=$!
cleanup() { "$flux" quit > /dev/null 2>&1; sleep 0.5; kill "$daemon" 2> /dev/null; rm -rf "$tmp"; }
trap cleanup EXIT INT TERM
fail() { echo "FAIL: $*" >&2; echo "--- daemon log" >&2; cat "$log" >&2; exit 1; }
wait_for() { # wait_for SECONDS COMMAND...
  t=$1; shift
  while [ "$t" -gt 0 ]; do "$@" && return 0; sleep 1; t=$((t - 1)); done
  return 1
}
in_log() { grep -q "$1" "$log"; }

wait_for 30 "$flux" status > /dev/null 2>&1 || fail "the daemon does not answer"
"$flux" show || fail "flux show"
wait_for 30 in_log "launcher window: " || fail "no window opened"
in_log "could not open the launcher window" && fail "the window could not open"
in_log "launcher window: $kind" || fail "expected a $kind window, got: $(grep -o 'launcher window: .*' "$log" | head -1)"
if [ -n "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
  wait_for 10 sh -c 'xwininfo -root -tree | grep -q dev.flux.Launcher' || fail "no dev.flux.Launcher window in the X11 tree"
fi
"$flux" toggle || fail "flux toggle (hide)"
sleep 1
"$flux" show || fail "flux show (again)"
sleep 1
[ "$(grep -c 'launcher window: ' "$log")" -ge 2 ] || fail "the window did not open a second time"
"$flux" status > /dev/null || fail "the daemon stopped answering"
kill -0 "$daemon" 2> /dev/null || fail "the daemon exited"
grep -E " ERROR |panicked" "$log" && fail "errors in the daemon log"
echo "ok: $kind window, show/hide/show, daemon alive"
