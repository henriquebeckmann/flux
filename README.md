# Flux

[![CI](https://github.com/henriquebeckmann/flux/actions/workflows/ci.yml/badge.svg)](https://github.com/henriquebeckmann/flux/actions/workflows/ci.yml)

Raycast/rofi-style launcher in Rust + GPUI (Zed, via git) with Lua extensions (mlua), SQLite and the system keyring.

```
cargo run -- daemon --dev     # start the resident daemon (--dev reloads extensions on change)
cargo run -- toggle           # show / hide it (bind this to a key, or use the portal shortcut)
cargo test --workspace
```
Keys: type to search · ↑/↓ or Ctrl+P/N navigate · Enter run · **Ctrl+K Action Panel** · Ctrl+Enter secondary action ·
Ctrl+↑/↓ search history · Esc back / clear / hide · full text editing (Ctrl+A/C/X/V, Home/End, Ctrl+←/→, Ctrl+Backspace, IME).

Root items (apps, commands, quicklinks), from the Action Panel: **Add to Favorites** (Ctrl+Shift+P; they head the empty
search, Ctrl+Shift+↑/↓ reorders them) · **Set Alias** (one word that finds the item first, shown as a tag; a quicklink's
keyword plays that role) · **Copy Deeplink** (`flux run <id>`, to bind the item to a key in your compositor, see
[daemon](docs/daemon.md)).

Fallback commands: whatever you type, the end of the list offers **Use "…" with…**: Search quicklinks (a `{query}` link of
kind Search), and, once turned on, Run in the Shell, Search Clipboard History, Search Emojis and Search Shell History.
Settings › **Fallback Commands** turns each on or off and orders them (Enter toggles, Ctrl+Shift+↑/↓ moves).

CI (GitHub Actions) runs the same checks you can run locally: `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --locked -- -D warnings` · `cargo test --workspace --locked` · `cargo deny check` ([cargo-deny](https://github.com/EmbarkStudios/cargo-deny), config in `deny.toml`). The code was reformatted once with rustfmt; `git config blame.ignoreRevsFile .git-blame-ignore-revs` makes `git blame` skip that commit.

On Wayland it uses layer-shell (centered overlay); elsewhere it falls back to a pop-up window.
Authoring: `flux create my-ext && cd my-ext && flux dev` · `flux validate|package|install|list|remove` ([CLI](docs/cli.md)).
Quicklinks: run **Create Quicklink** to save a name, a link (http, https or mailto) and an optional keyword; type the keyword (or the name) in the launcher and press Enter to open it in the default browser. A link may use `{query}` (text typed after the keyword: `gs rust` → `https://github.com/search?q={query}`), `{clipboard}` (last copied text of Clipboard History), `{date}` (`YYYY-MM-DD`), `{time}`, `{datetime}`, `{day}` and `{uuid}`. **Search Quicklinks** lists them: Enter open · Ctrl+E edit · Ctrl+D duplicate · Ctrl+N create · Action Panel to delete.

Custom commands: **Create Custom Command** saves a name and a shell script (run with `$SHELL -c` from your home folder,
`FLUX=1` set), with up to three named arguments that arrive as `$1`…`$3` (never pasted into the script). Type the name
(or its alias) and Enter to run it; text after the name fills `$1` (`kill port 8080`), anything still missing is asked in
a form. Each one either shows its output (exit code, Run Again) or runs in the background. **Search Custom Commands**
lists them with the script: Enter run · Ctrl+E edit · Ctrl+D duplicate · Ctrl+N create · Action Panel to delete.
`flux run custom:<id> --text …` passes the text as `$1`.

Snippets: one Markdown file each in `~/.local/share/flux/snippets/` (edit them in any editor; the launcher rereads the
folder whenever it opens), with an optional frontmatter (`name`, `keyword`). **Create Snippet** writes one. Find it by
name or keyword: Enter pastes it into the window behind the launcher (`wl-copy` + `wtype`; without `wtype` it is only
copied and a notification says so), Ctrl+Enter copies. The text may use the quicklink placeholders plus
`{argument name="Who"}` (asked in a form first) and `{cursor}`. **Search Snippets** lists them with their text:
Enter paste · Ctrl+Enter copy · Ctrl+E edit · Ctrl+D duplicate · Ctrl+N create · Action Panel to delete or open the folder.

Extensions in `extensions/`: files, processes, pass, system, timers. `demo` and `github` are examples that only load with `--dev` and are not installed.
Docs: [extensions](docs/extensions.md) · [components](docs/ui-components.md) · [reactivity](docs/reactivity.md) · [http](docs/http.md) · [security](docs/security.md) · [permissions](docs/permissions.md) · [protocol](docs/protocol.md) · [lifecycle](docs/lifecycle.md) · [API versioning](docs/api-versioning.md) · [resources](docs/resources.md) · [installing](docs/distribution.md) · [daemon & global shortcut](docs/daemon.md) · [adding APIs](docs/adding-apis.md).
