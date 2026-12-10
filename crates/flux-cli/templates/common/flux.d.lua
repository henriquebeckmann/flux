---@meta
-- Type stubs for the Flux extension API (editor completion only; nothing here runs).
-- Full reference: docs/ui-components.md, docs/reactivity.md, docs/http.md

---@class FluxAction
---@field title string
---@field description? string
---@field shortcut? string        e.g. "ctrl+shift+c"; the first action is Enter, the second Ctrl+Enter
---@field style? "default"|"secondary"|"destructive"
---@field confirm? boolean|string|{title?: string, message?: string}
---@field on_action fun(): any    may return a view (replaces the screen)

---@class FluxIcon
---@field name? string            built-in icon name (see docs/ui-components.md)
---@field text? string            emoji or short text
---@field image? any
---@field tint? string            color name or #rrggbb

---@class FluxAccessory
---@field text? string
---@field icon? string|FluxIcon
---@field tag? string|{text: string, color?: string}
---@field progress? number        0..1
---@field tooltip? string

---@class FluxEmptyView
---@field title? string
---@field description? string
---@field icon? string|FluxIcon

---@class FluxDetailBlock           ui.Detail.Markdown { "…" }, ui.ProgressBar { … } or ui.LoadingIndicator { … }

---@class FluxMetaItem              ui.Detail.Metadata.Label, TagList, Link or Separator
---@class FluxMetaTag               ui.Detail.Metadata.TagList.Item
---@class FluxMetadata              ui.Detail.Metadata { … }

---@class FluxMetaLabelProps
---@field title string
---@field text? string
---@field icon? string|FluxIcon

---@class FluxMetaTagListProps
---@field title string
---@field tags? FluxMetaTag[]
---@field [integer] FluxMetaTag     ui.Detail.Metadata.TagList.Item { text = "lua", color = "blue" }

---@class FluxMetaLinkProps
---@field title string
---@field text? string              defaults to the url
---@field url string                only http://, https:// and mailto:

---@class FluxMetadataComponent
---@overload fun(items: FluxMetaItem[]): FluxMetadata
---@field Label fun(props: FluxMetaLabelProps): FluxMetaItem
---@field TagList FluxMetaTagListComponent
---@field Link fun(props: FluxMetaLinkProps): FluxMetaItem
---@field Separator fun(props?: table): FluxMetaItem

---@class FluxMetaTagListComponent
---@overload fun(props: FluxMetaTagListProps): FluxMetaItem
---@field Item fun(props: {text: string, color?: string}): FluxMetaTag

---@class FluxProgressBarProps
---@field value? number             0..1; leave it out for an indeterminate bar
---@field label? string

---@class FluxLoadingIndicatorProps
---@field label? string

---@class FluxDetailProps
---@field title? string
---@field markdown? string          shown first
---@field is_loading? boolean
---@field metadata? FluxMetadata
---@field actions? FluxAction[]
---@field on_key? table<string, fun()>
---@field on_appear? fun()
---@field on_disappear? fun()
---@field [integer] FluxDetailBlock

---@class FluxListItem
---@class FluxListItemDetail        ui.List.Item.Detail { … }
---@class FluxListSection
---@class FluxList

---@class FluxListItemDetailProps
---@field markdown? string          shown first
---@field metadata? FluxMetadata    shown under the content, one row per entry
---@field [integer] FluxDetailBlock ui.Detail.Markdown, ui.ProgressBar and ui.LoadingIndicator, in order

---@class FluxListItemProps
---@field key? string               unique in the list; keeps selection and scroll across updates
---@field title string
---@field subtitle? string
---@field icon? string|FluxIcon
---@field accessories? (string|FluxAccessory)[]   hidden while the detail panel is shown
---@field keywords? string[]        extra search terms
---@field group? string             matched by the header `filter` (besides the section key)
---@field actions? FluxAction[]     the first is Enter, the second Ctrl+Enter
---@field detail? FluxListItemDetail  drawn on the right when the list has `is_showing_detail`

---@class FluxViewFilter
---@field all_label? string         label of the "no filter" row (default "All")
---@field options { value: string, title?: string }[]  `value` must equal a section `key` or an item `group` unless `on_filter_change` is set

---@class FluxListSectionProps
---@field key? string
---@field title? string
---@field subtitle? string
---@field items? FluxListItem[]
---@field [integer] FluxListItem

---@class FluxListProps
---@field title? string
---@field search_bar_placeholder? string
---@field filtering? boolean        false: show exactly what you send (remote search)
---@field filter? FluxViewFilter    header dropdown (Ctrl+F) that narrows the list to one section
---@field on_filter_change? fun(value: string?)  you filter yourself; `nil` = all
---@field pinnable? boolean|string  items can be pinned (Ctrl+Shift+P, or Pin in Ctrl+K); a name keeps a separate set of pins
---@field is_loading? boolean       thin progress bar under the search field
---@field is_showing_detail? boolean  list on the left, the selected item's `detail` on the right
---@field selected_key? string
---@field empty? FluxEmptyView
---@field actions? FluxAction[]     global actions, after the item's own
---@field on_search_change? fun(text: string)
---@field on_selection_change? fun(key: string?)
---@field on_key? table<string, fun()>   view-scoped shortcuts, e.g. ["ctrl+d"]
---@field on_appear? fun()
---@field on_disappear? fun()
---@field [integer] FluxListSection|FluxListItem|FluxEmptyView

---@class FluxListItemComponent
---@overload fun(props: FluxListItemProps): FluxListItem
---@field Detail fun(props: FluxListItemDetailProps): FluxListItemDetail

---@class FluxView<S>
---@field state S                 read-only; change it with self:set
local View = {}
---@param patch table
function View:set(patch) end
---@param ... string
function View:unset(...) end
---@param fn fun(state: table): table?
function View:update(fn) end
---Runs `fn` in the background. A task with the same name replaces the running one; closing the screen cancels it.
---@param name string
---@param fn fun()
function View:task(name, fn) end
---Runs `fn` in the background, not tied to the screen: it survives closing the screen or the launcher.
---@param fn fun()
function View:detach(fn) end
---@param name? string
function View:cancel(name) end
---@param view any
function View:push(view) end
function View:pop() end
function View:close() end

---@class FluxHttpError
---@field kind "timeout"|"cancelled"|"network"|"too_large"|"denied"|"invalid"
---@field message string

---@class FluxResponse
---@field status integer
---@field ok boolean
---@field url string
---@field redirected boolean
---@field headers table<string, string>
---@field body string
local Response = {}
---@return any
function Response:json() end
---@return string
function Response:text() end

---@class FluxHttpOptions
---@field headers? table<string, string|number>
---@field query? table<string, string|number|boolean|(string|number)[]>
---@field json? any
---@field body? string
---@field form? table<string, string|number|boolean>
---@field timeout? number         seconds, default 30
---@field max_bytes? integer      default 10 MB
---@field follow_redirects? boolean
---@field signal? any             from flux.task.token()

---@class Flux
flux = {}

flux.ui = {}
---@param def {state?: table, init?: fun(self: FluxView), render: fun(self: FluxView): any}
function flux.ui.view(def) end
---@param props FluxListProps
---@return FluxList
function flux.ui.List(props) end
---@param props FluxListSectionProps
---@return FluxListSection
flux.ui.List.Section = function(props) end
---@type FluxListItemComponent
flux.ui.List.Item = setmetatable({}, { __call = function(_, props) end })
---@param props FluxEmptyView
---@return FluxEmptyView
flux.ui.List.EmptyView = function(props) end
---@param props table
function flux.ui.Grid(props) end
flux.ui.Grid.Section = function(props) end
flux.ui.Grid.Item = function(props) end
flux.ui.Grid.EmptyView = function(props) end
---@param props FluxDetailProps
function flux.ui.Detail(props) end
---@param props string|{text: string}
---@return FluxDetailBlock
flux.ui.Detail.Markdown = function(props) end
---@type FluxMetadataComponent
flux.ui.Detail.Metadata = setmetatable({}, { __call = function(_, items) end })
---@param props table
function flux.ui.Form(props) end
flux.ui.Form.TextField = function(props) end
flux.ui.Form.PasswordField = function(props) end
flux.ui.Form.TextArea = function(props) end
flux.ui.Form.Checkbox = function(props) end
flux.ui.Form.Dropdown = function(props) end
flux.ui.Form.TagPicker = function(props) end
flux.ui.Form.DatePicker = function(props) end
flux.ui.Form.FilePicker = function(props) end
flux.ui.Form.Separator = function(props) end
flux.ui.Form.Description = function(props) end
---@param props FluxAction
function flux.ui.Action(props) end
function flux.ui.ActionPanel(actions) end
---@param props FluxIcon
function flux.ui.Icon(props) end
function flux.ui.Image(props) end
---@param props FluxProgressBarProps
---@return FluxDetailBlock
function flux.ui.ProgressBar(props) end
---@param props FluxLoadingIndicatorProps
---@return FluxDetailBlock
function flux.ui.LoadingIndicator(props) end
function flux.ui.close() end

---@param url string
---@param opts? FluxHttpOptions
---@return FluxResponse?, FluxHttpError?
function flux.http.get(url, opts) end
function flux.http.post(url, opts) end
function flux.http.put(url, opts) end
function flux.http.patch(url, opts) end
function flux.http.delete(url, opts) end
function flux.http.request(opts) end

flux.json = {}
---@return string
function flux.json.encode(value, pretty) end
---@return any
function flux.json.decode(text) end

flux.task = {}
---@return {cancel: fun(self), is_cancelled: fun(self): boolean}
function flux.task.token() end
---Waits without blocking anything; cancelled together with the task.
---@param seconds number
function flux.task.sleep(seconds) end

flux.storage = {}
function flux.storage.get(key) end
function flux.storage.set(key, value) end
function flux.storage.remove(key) end
function flux.storage.clear() end
flux.storage.cache = {}
flux.storage.secure = {}

flux.preferences = {}
function flux.preferences.get(name) end
function flux.preferences.getAll() end
function flux.preferences.set(name, value) end

flux.clipboard = {}
function flux.clipboard.getText() end
---@param opts? { sensitive?: boolean, clear_after?: number } `sensitive` keeps clipboard managers from recording it; `clear_after` (seconds) empties the clipboard later unless something else was copied.
function flux.clipboard.setText(text, opts) end

flux.process = {}
function flux.process.exec(cmd, args, opts) end
function flux.process.spawn(cmd, args) end
function flux.process.kill(pid, signal) end

flux.filesystem = {}
function flux.filesystem.home() end
function flux.filesystem.list(path, opts) end
function flux.filesystem.stat(path) end
function flux.filesystem.exists(path) end
function flux.filesystem.read_text(path, opts) end
function flux.filesystem.open(path) end
function flux.filesystem.join(...) end
function flux.filesystem.basename(path) end
function flux.filesystem.dirname(path) end
function flux.filesystem.extension(path) end

flux.browser = {}
function flux.browser.open(url) end

flux.navigation = {}
function flux.navigation.push(view) end
function flux.navigation.pop() end
function flux.navigation.replace(view) end

flux.logger = {}
function flux.logger.debug(...) end
function flux.logger.info(...) end
function flux.logger.warn(...) end
function flux.logger.error(...) end

flux.environment = {}
flux.lifecycle = {}
function flux.lifecycle.on_unload(fn) end
