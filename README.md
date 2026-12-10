# Flux

Raycast/rofi-style launcher in Rust + GPUI (Zed, via git) with Lua extensions (mlua), SQLite and the system keyring.

```
cargo run -- daemon --dev     # start the resident daemon (--dev reloads extensions on change)
cargo run -- toggle           # show / hide it (bind this to a key, or use the portal shortcut)
cargo test --workspace
```
Keys: type to search · ↑/↓ or Ctrl+P/N navigate · Enter run · **Ctrl+K Action Panel** · Ctrl+Enter secondary action ·
Ctrl+↑/↓ search history · Esc back / clear / hide · full text editing (Ctrl+A/C/X/V, Home/End, Ctrl+←/→, Ctrl+Backspace, IME).

On Wayland it uses layer-shell (centered overlay); elsewhere it falls back to a pop-up window.
Authoring: `flux create my-ext && cd my-ext && flux dev` · `flux validate|package|install|list|remove` ([CLI](docs/cli.md)).
Quicklinks: run **Create Quicklink** to save a name, a link (http, https or mailto) and an optional keyword; type the keyword (or the name) in the launcher and press Enter to open it in the default browser. A link may use `{query}` (text typed after the keyword: `gs rust` → `https://github.com/search?q={query}`), `{clipboard}` (last copied text of Clipboard History) and `{date}` (`YYYY-MM-DD`). **Search Quicklinks** lists them: Enter open · Ctrl+E edit · Ctrl+D duplicate · Ctrl+N create · Action Panel to delete.

Extensions in `extensions/`: calculator, files, processes, pass, system, timers. `demo` and `github` are examples that only load with `--dev` and are not installed.
Docs: [extensions](docs/extensions.md) · [components](docs/ui-components.md) · [reactivity](docs/reactivity.md) · [http](docs/http.md) · [security](docs/security.md) · [permissions](docs/permissions.md) · [protocol](docs/protocol.md) · [lifecycle](docs/lifecycle.md) · [API versioning](docs/api-versioning.md) · [resources](docs/resources.md) · [installing](docs/distribution.md) · [daemon & global shortcut](docs/daemon.md) · [adding APIs](docs/adding-apis.md).
