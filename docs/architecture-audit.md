# Architecture audit (Stage 4 baseline)

Snapshot taken at the start of Stage 4, before any hardening change. It records
what the code did **then**; later sections of the docs describe the result.

## Crates and dependencies

```
flux-api       serde only; contracts (view tree, patches, requests/events)
flux-runtime   flux-api; mlua, tokio, reqwest  -> supervisor + one worker thread per extension
flux-platform  flux-api; ashpd, oo7, reqwest   -> portal, keyring, daemon socket, images
flux-core      flux-api, flux-runtime; rusqlite -> GPUI-free application logic
flux-cli       flux-api, flux-core, flux-platform, flux-runtime
flux (root)    flux-api, flux-core, flux-platform, flux-cli, gpui
```

UI -> Core is a direct in-process call. Core -> Runtime is an unbounded
`tokio::mpsc` of `RuntimeRequest`; Runtime -> Core is an unbounded
`async_channel` of `RuntimeEvent`. Nothing crossing those channels is
serialized. The daemon socket is a one-shot line protocol without versioning.

## Main risks found

| # | Risk | Where |
|---|------|-------|
| 1 | Threads are not a security boundary; a stuck thread is abandoned, never killed | `supervisor.rs` stop_worker |
| 2 | Abandoned/stale worker keeps emitting events and re-registers view owners (no generation) | `views.rs` instantiate, `Shared.owners` |
| 3 | Views of a reloaded/disabled/crashed extension stay on screen, requests are dropped silently | `worker.rs` unload, `supervisor.rs` owner_of, `navigator.rs` |
| 4 | Crash detected lazily on next send; no backoff; `Crashed` never clears; panic payload lost; init failure loops | `supervisor.rs` send, `worker.rs` |
| 5 | Children: `process.spawn`/`browser.open` untracked and unbounded; `kill` accepts any same-uid pid; `exec` output/timeout uncapped | `api.rs` |
| 6 | Permissions: 4 of 9 names have no enforcement; only runtime layer checks; absolute image paths skip the fs denylist; `max_bytes` uncapped; proxy env may bypass the resolver guard | `api.rs`, `build.rs`, `http.rs` |
| 7 | No lifecycle events (loaded/unloaded/reloaded/crashed, started/cancelled); aborted commands emit no `CommandFinished` | `flux-api/lib.rs` |
| 8 | `api_version`: only upper bound checked, missing means "current" | `manifest.rs` |
| 9 | Distribution: no release profile, packaging, static .desktop/icon/unit; `app_id` mismatch; extensions only from cwd | root |
| 10 | Test gaps: reload/crash with views on the stack, malformed IPC, serde round-trip of requests/events, UI | tests |

## Follow-up: test gaps (#10)

Where each gap from risk #10 is covered now:

| Gap | Covered by |
|-----|------------|
| Reload/crash with views on the stack | `crates/flux-core/src/tests/lifecycle.rs` (screens and loading placeholders of the extension close, other extensions keep theirs) |
| Malformed IPC | wire frames: `crates/flux-api/src/wire.rs` (oversized, truncated, malformed, unknown kinds); daemon socket: `crates/flux-platform/src/ipc.rs` (framing-breaking arguments, oversized line, invalid UTF-8, clients that hang up, `status` without a handler) |
| Serde round-trip of requests/events | `crates/flux-api/src/wire.rs` (`frames_round_trip_with_header_fields`, `events_survive_the_wire`) |
| UI | the editing model `src/ui/text_buffer.rs`, and the form widgets' key handling (dropdown, tags, calendar, file chips, typed paths), moved out of GPUI into `src/ui/form_keys.rs` |

Still not covered by automated tests: painting and layout of the GPUI widgets (`launcher/`, `form_ui.rs`,
`text_input.rs`, `text_area.rs`, including the caret and the vertical movement of `TextArea`, which depend on text
shaping). `scripts/visual/run.sh` checks them on a real Hyprland session.

The daemon socket serves one client at a time: a client that connects and stays silent delays the next one until its
2 s read timeout (tested). That is accepted because only the user can open the socket (mode `0600`).

## Follow-up: threads and stale views (#1, #3)

**#1 Threads are not a security boundary.** Extensions run in `flux host` processes:

| Check | Where |
|-------|-------|
| Process isolation is the default; threads only with `[host] isolation = "thread"` in config.toml (development) | `crates/flux-core/src/config.rs` |
| A host that cannot start leaves the extension *Failed*; it never falls back to a thread | `supervisor.rs` start_record |
| Declarations (`manifest.lua`, `preferences.lua`) are evaluated in a confined `flux host --eval` | `eval.rs`, `crates/flux-runtime/tests/eval_isolated.rs` |
| The launcher's broker Lua state only calls Flux's own functions with JSON arguments, never extension code | `broker.rs` |
| A host stuck in C code is killed, during a command and while unloading | `tests/host.rs`: `a_hung_host_is_killed_for_real`, `a_host_stuck_in_on_unload_is_killed_when_the_extension_reloads` |

Thread mode keeps the old limits (a stuck thread is abandoned, nothing is confined) and says so: its isolation shows as
"thread, not isolated".

**#3 Views of a reloaded/disabled/crashed extension.** Resolved: the runtime reports the extension's open views in
`ExtensionReloaded`, `ExtensionUnloaded` and `ExtensionCrashed`, and the launcher closes them with a message
(`crates/flux-core/src/tests/lifecycle.rs`, `crates/flux-runtime/tests/lifecycle.rs`).

## Host capabilities (this machine)

- Landlock ABI **10** (`landlock_create_ruleset(VERSION)`), LSM list includes `landlock`.
- seccomp available through `prctl` (no filter inherited by the shell).
- cgroup v2; `cpu memory pids` delegated to the user manager.
- `systemd-run --user` available; user namespaces allowed.

Other machines may have older kernels. The design therefore reports what was
actually applied instead of assuming it.
