# Managing extensions

* **Unique id**: the manifest `name`. If two folders declare the same id the first wins and the second is reported as invalid.
* **Status** per extension: `Running`, `Disabled`, `Invalid` (with every error) or `Restarted` (crashed or unresponsive and replaced).
  An invalid extension never prevents the others from loading.
* **Where**: *development* folders (`./extensions`, `~/.config/flux/extensions`, `flux dev` attachments) and *installed* ones
  (`~/.local/share/flux/installed/<id>`). Logs: `~/.local/state/flux/logs/<id>.log` (1 MB rotation); the last 1000 lines and the last errors are
  kept in memory.
* **Manage Extensions** (launcher command): version, source and status per extension; actions *Show Details* (version, author, licence,
  permissions, allowed hosts, commands), *Enable/Disable*, *Reload*, *Show Logs*, *Show Errors*, *Remove* (confirmed; installed extensions only),
  *Open Folder*, *Copy Path*. The list updates in place as the runtime reports changes.
* **Reload** is per extension (its `on_unload` hooks run, a new thread and Lua state start); editing a file in `--dev` reloads only that extension.
* **Install** validates first, stages in a temporary folder and renames, so a failure never leaves a half-installed extension.
  Archives are checked against zip-slip, symlinks, more than 5 000 entries / 10 MB per file / 50 MB total (measured on what is *read*, not declared).
* **Remove** keeps the extension's data; `flux remove <id> --purge` also deletes its storage, preferences, data folder and its secrets in the
  keyring (password preferences and `storage.secure`, every item tagged `application=flux extension=<id>`). If the keyring is locked or missing
  the extension is still removed and the command prints how to delete them later (`secret-tool clear application flux extension <id>`).
  `dist/uninstall.sh --purge` clears every Flux secret (`secret-tool clear application flux`).
* Screens of an extension that reloads, is disabled or crashes are closed, with a message saying why; other extensions keep theirs.
