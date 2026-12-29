# API changelog

## API 1 (Flux 0.1)
Additions since the first API 1 builds (all backwards compatible):
* Permissions split into capabilities (`process.execute`, `clipboard.write`, …) and `grants`; old names still load with a warning.
* `flux.filesystem.write_text`, `flux.process.exec` result field `truncated`, `flux.http` error kind `too_many_requests`.
* `api_version` accepts a string; `min_flux_version`.
* `ui.List`: `is_showing_detail` and, per item, `detail = ui.List.Item.Detail { markdown, ui.ProgressBar{…}, …, metadata }` split the screen into the list and a detail panel.
* Native screens (not Lua yet) can also use `DetailBlock::Image` and `DetailBlock::Swatch` in a detail; the built-in Clipboard History uses them.
* `flux.clipboard.setText(text, { sensitive, clear_after })` (and `flux.action.copy{ sensitive, clear_after }`): `sensitive` marks the copy so clipboard managers skip it; `clear_after` (seconds) empties the clipboard later unless something else was copied meanwhile.
* `confirm = { title, message? }` on a command in `manifest.lua`: the launcher asks (the same popup as an action's `confirm`) before the command starts; only when confirmed is it run. For no-view commands that end the session or power the machine off (the System example).
* `icon` on `ui.Action` (any icon a list item takes): shown before the action's title in the Action Panel. `flux.action.copy` and `flux.action.open` get one by default.
* `self:detach(fn)` on `ui.view`: background work that is not cancelled when the screen or the launcher closes (an action can `flux.ui.close()` and finish later).

Deprecated (still working): `flux.ui.list` → `flux.ui.List`, `flux.ui.input` → `flux.ui.Input`; legacy permission names.

Behaviour that now has limits (see [resources.md](resources.md)): live coroutines, concurrent HTTP requests, background processes,
`exec` output size and timeout, `http` `max_bytes`, tasks running at once.

* `flux.process.exec/spawn`: in process-isolated deployments commands run confined; list the ones that need the desktop in `grants.exec_unconfined`.
* `flux.process.kill`: only processes the extension started, unless `grants.kill = "user"`. **This narrows behaviour**: extensions that signal other processes must declare it (the Process Manager example does).
* `flux.http`: bodies are capped at 8 MB (`http_max_mb`) because the launcher returns them in a single message.

API 2 (not released): `process.execute` without `grants.exec` is rejected.
