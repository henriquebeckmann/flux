local ui = flux.ui

local FILES = {
    { name = "README.md", kind = "Markdown", size = "4 KB", about = "The project overview: what it is, how to build it and where to start.", url = "https://commonmark.org" },
    { name = "Cargo.toml", kind = "TOML", size = "1 KB", about = "The manifest of the Rust workspace: members, dependencies and profiles.", url = "https://toml.io" },
    { name = "main.rs", kind = "Rust", size = "12 KB", about = "```rust\nfn main() {\n    println!(\"hello\");\n}\n```", url = "https://www.rust-lang.org" },
    { name = "notes.txt", kind = "Text", size = "300 B", about = "A plain note without any link." },
}

function main()
    return ui.view {
        state = { detail = true },

        render = function(self)
            local items = {}
            for _, f in ipairs(FILES) do
                local metadata = {
                    ui.Detail.Metadata.Label { title = "Size", text = f.size, icon = "file" },
                    ui.Detail.Metadata.TagList { title = "Kind", ui.Detail.Metadata.TagList.Item { text = f.kind, color = "blue" } },
                }
                if f.url then
                    metadata[#metadata + 1] = ui.Detail.Metadata.Separator {}
                    metadata[#metadata + 1] = ui.Detail.Metadata.Link { title = "More", text = f.url, url = f.url }
                end
                items[#items + 1] = ui.List.Item {
                    key = f.name, title = f.name, subtitle = f.kind, icon = "file",
                    accessories = { { text = f.size } }, -- hidden while the detail is shown
                    -- Shown on the right while `is_showing_detail` is true.
                    detail = ui.List.Item.Detail {
                        markdown = "## " .. f.name .. "\n\n" .. f.about,
                        metadata = ui.Detail.Metadata(metadata),
                    },
                    actions = { ui.Action { title = "Copy name", on_action = function() flux.clipboard.setText(f.name); flux.ui.close() end } },
                }
            end
            return ui.List {
                is_showing_detail = self.state.detail,
                search_bar_placeholder = "Search files…",
                -- Whether to show the detail is the extension's call: keep it in the state and flip it from an action.
                actions = {
                    ui.Action {
                        title = self.state.detail and "Hide Detail" or "Show Detail",
                        shortcut = "ctrl+d",
                        on_action = function() self:set { detail = not self.state.detail } end,
                    },
                },
                ui.List.Section { key = "files", title = "Files", items = items },
            }
        end,
    }
end
