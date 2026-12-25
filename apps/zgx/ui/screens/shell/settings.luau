-- Settings, in the main window's page: its pages listed at the left, the one open beside them (the route's `settings/:page`).

local motion = require("@ds/motion")
local ds = require("@ds")
local locale = require("@ds/locale")
local route = require("@app/screens/shell/route")

local M = {}

export type Page = {
	id: string,
	title: string,
	icon: string?,
	view: () -> Node,
	before: string?,
	group: string?,
	tile: { label: string, hue: string? }?,
}

local order = ui.state("shell_settings_pages", {} :: { string })
local pages: { [string]: Page } = {}
M.pages = order

local extras: { [string]: () -> { Page } } = {}
local extra_names: { string } = {}

function M.extra(name: string, list: () -> { Page })
	if not extras[name] then
		table.insert(extra_names, name)
	end
	extras[name] = list
end

local function extra_pages(): { Page }
	local out: { Page } = {}
	for _, name in extra_names do
		for _, page in extras[name]() do
			table.insert(out, page)
		end
	end
	return out
end

function M.page(id: string): Page?
	if pages[id] then
		return pages[id]
	end
	for _, page in extra_pages() do
		if page.id == id then
			return page
		end
	end
	return nil
end

local head: (() -> Node)? = nil
local replaces: (() -> boolean)? = nil
function M.head(build: () -> Node, opts: { replaces: (() -> boolean)? }?)
	head = build
	replaces = if opts then opts.replaces else nil
end

M.scroll = ui.state("shell_settings_scroll", 0)
-- How wide the list is, for what the page draws beside it (screens/shell/page).
M.nav_w = ui.state("shell_settings_nav_w", 0)

function M.add(page: Page)
	pages[page.id] = page
	if table.find(order:peek(), page.id) then
		return
	end
	local ids = table.clone(order:peek())
	local at = if page.before then table.find(ids, page.before) else nil
	table.insert(ids, at or #ids + 1, page.id)
	order:set(ids)
end

local TITLE_H = 38

M.add {
	id = "archived",
	title = "Archived",
	icon = "archive-minimalistic",
	group = "Workspace",
	view = function(): Node
		return require("@app/screens/settings/archived").view()
	end,
}

-- What the left column lists: a section opens its first page, and shows the others under it.
type Section = { id: string, pages: { string } }
local SECTIONS: { Section } = {
	{ id = "general", pages = { "general", "notifications", "activity", "files" } },
	{ id = "appearance", pages = { "appearance" } },
	{ id = "nemo", pages = { "voice" } },
	{ id = "subscriptions", pages = { "providers" } },
	{ id = "projects", pages = { "projects", "archived" } },
	{ id = "shortcuts", pages = { "shortcuts" } },
	{ id = "advanced", pages = { "browser", "browser_history", "mcp", "appshots", "plugins", "templates", "about" } },
}
local LAST = SECTIONS[#SECTIONS]

-- A section's pages that are there. One no section names, a plugin's own among them, is under the last, before About.
local function pages_of(section: Section): { Page }
	local out: { Page } = {}
	if section ~= LAST then
		for _, id in section.pages do
			if pages[id] then
				table.insert(out, pages[id])
			end
		end
		return out
	end
	local placed: { [string]: boolean } = {}
	for _, s in SECTIONS do
		for _, id in s.pages do
			placed[id] = true
		end
	end
	local own: { Page } = {}
	for _, id in order:get() do
		if pages[id] and not placed[id] then
			table.insert(own, pages[id])
		end
	end
	for _, page in extra_pages() do
		table.insert(own, page)
	end
	for _, id in section.pages do
		if id == "about" then
			table.move(own, 1, #own, #out + 1, out)
		end
		if pages[id] then
			table.insert(out, pages[id])
		end
	end
	return out
end

function M.section_of(id: string?): string
	for _, s in SECTIONS do
		if id and table.find(s.pages, id) then
			return s.id
		end
	end
	return if id == nil then SECTIONS[1].id else LAST.id
end

local TITLE_KEYS: { [string]: { string } } = {
	general = { "General", "settings.general.title" },
	appearance = { "Appearance", "settings.appearance.title" },
	activity = { "Activity", "settings.activity.title" },
	notifications = { "Notifications", "settings.notifications.title" },
	voice = { "Voice", "settings.voice.title" },
	files = { "Files", "settings.files.title" },
	browser = { "Browsing", "settings.browser.page_title" },
	browser_history = { "History", "settings.browser_history.title" },
	shortcuts = { "Shortcuts", "settings.shortcuts.title" },
	appshots = { "Appshots", "settings.appshots.title" },
	providers = { "Providers", "settings.providers.title" },
	mcp = { "MCP", "settings.mcp.title" },
	projects = { "Projects", "settings.projects.title" },
	about = { "About & updates", "settings.about.title" },
	archived = { "Archived", "settings.archived.title" },
	plugins = { "Plugins", "plugins.page.title" },
	templates = { "Templates", "templates.page.title" },
}
local function title_of(id: string, title: string): string
	local known = TITLE_KEYS[id]
	return if known and known[1] == title then ui.t(known[2]):get() else title
end
function M.title_of(id: string, fallback: string?): string
	local page = M.page(id)
	return title_of(id, if page then page.title else (fallback or id))
end

-- What the window's top line says: the section, or its page when it isn't the first.
function M.heading_of(id: string): string
	for _, s in SECTIONS do
		if s ~= LAST and s.pages[1] == id then
			return locale.s(`settings.section.{s.id}`)
		end
	end
	return M.title_of(id)
end

function M.View(props: { inset: boolean?, collapsed: State<boolean>? }?): Node
	local inset = props ~= nil and props.inset == true
	local collapsed = if props then props.collapsed else nil
	local list_open = ui.use_state(if collapsed and collapsed:peek() then 0 else 1)
	if collapsed then
		local was = collapsed:peek()
		ui.effect(function()
			local now = collapsed:get()
			if now ~= was then
				was = now
				anime.animate(list_open, motion.params({
					value = if now then 0 else 1,
					duration = motion.sidebar.duration,
					ease = motion.sidebar.ease,
				}) :: any)
			end
		end)
	end
	local function list_w(): number
		local fit: any = require("@app/screens/shell/fit")
		local sidebar: any = require("@app/screens/shell/sidebar")
		return math.clamp(sidebar.width:get(), fit.SIDEBAR_MIN, fit.SIDEBAR_MAX)
	end
	local function bar(): number
		return ds.TitleBar.bar_height()
	end
	ds.Settings.said_above = inset
	if inset then
		ui.effect(function()
			local w = list_open:get() * list_w()
			if M.nav_w:peek() ~= w then
				M.nav_w:set(w)
			end
		end)
	end
	local target = M.scroll:peek()
	local shown = ui.use_state(target)
	local settled = target <= 0
	local view = ui.ref()
	local function laid_out(h: number)
		if settled then
			return
		end
		shown:set(target)
		if h - (view.height or 0) >= target - 0.5 then
			settled = true
			M.scroll:set(target)
		end
	end
	local function scrolled(): boolean
		if not settled then
			settled = true
			M.scroll:set(shown:peek())
		end
		return false
	end
	ui.effect(function()
		local y = shown:get()
		if settled and math.abs(M.scroll:peek() - y) > 0.5 then
			M.scroll:set(y)
		end
	end)
	ui.effect(function()
		local want = M.scroll:get()
		if settled and math.abs(want - shown:peek()) > 0.5 then
			shown:set(want)
		end
	end)
	return ui.row {
		id = "settings",
		w_full = true,
		h_full = true,
		min_h = 0,
		ui.div {
			id = "settings-nav",
			hook = "settings.nav",
			h_full = true,
			on_resize = function(size: Size)
				if size.h > 0 then
					require("@app/screens/shell/nemo").room:set(size.h)
				end
			end,
			shrink = 0,
			relative = true,
			overflow = if inset then "hidden" else nil,
			w = if inset
				then function(): number
					return ui.raw(list_open:get() * list_w(), "the list's width, folding")
				end
				else nil,
			hidden = if inset
				then function(): boolean
					return list_open:get() <= 0
				end
				else nil,
			ds.Settings.Nav {
				card = inset,
				value = ui.computed(function(): string?
					return route.current:get().page
				end) :: any,
				on_choose = function(id: string)
					M.scroll:set(0)
					route.settings(if id == `section:{LAST.id}` then pages_of(LAST)[1].id else id)
				end,
				width = require("@app/screens/shell/sidebar").width,
				min_w = require("@app/screens/shell/fit").SIDEBAR_MIN,
				max_w = require("@app/screens/shell/fit").SIDEBAR_MAX,
				top = if inset then nil else TITLE_H,
				lead = {
					ui.row {
						mx = if inset then ui.raw(-8, "to the window's edge, which moves it too") else nil,
						shrink = 0,
						h = if inset then bar else nil,
						pl = if inset
							then function(): number
								return ui.raw(math.max(ds.TitleBar.start(), 8), "past the window's own buttons")
							end
							else nil,
						window_drag = inset,
						pb = if inset then 0 else "$space.1",
						gap = "$space.1",
						items = "center",
						ds.IconButton {
							icon = "alt-arrow-left",
							label = ui.t("settings.shell.back"),
							tooltip = locale.s("settings.shell.back"),
							size = "sm",
							tone = "quiet",
							on_click = route.leave_settings,
						},
						ui.text { ui.t("settings.shell.heading"), text_size = "$font.size.lg", weight = "$font.weight.semibold", color = "$text.primary" },
					},
					require("@app/screens/shell/nemo").Card { quiet = true },
				},
				items = function(): { any }
					local out: { any } = {}
					local open = M.section_of(route.current:get().page)
					for _, section in SECTIONS do
						local list = pages_of(section)
						local first = list[1]
						if first then
							local alone = section ~= LAST
							table.insert(out, {
								value = if alone then first.id else `section:{section.id}`,
								label = ui.t(`settings.section.{section.id}`),
								open = section.id == open,
								class = "settings-nav-section",
							})
							if section.id == open then
								for i = if alone then 2 else 1, #list do
									local page = list[i]
									table.insert(out, { value = page.id, label = title_of(page.id, page.title), tile = page.tile, inner = true, class = "settings-nav-row" })
								end
							end
						end
					end
					return out
				end,
				head = if head then head() else nil,
				hide_rows = replaces,
				foot = ui.slot("settings.nav", { w_full = true, gap = "$zeron.list.gap" }),
				account = ui.text {
					function(): string
						return `Helm {require("@app/screens/settings/about").now:get().app_version}`
					end,
					id = "settings-version",
					literal = true,
					px = "$space.2",
					font = "$font.mono",
					text_size = "$font.size.xs",
					color = "$text.tertiary",
				},
			},
			if inset then nil else ui.div { id = "settings-nav-drag", absolute = true, left = 0, right = 0, top = 0, h = TITLE_H, window_drag = true },
		},
		ui.column {
			grow = 1,
			min_w = 0,
			h_full = true,
			hidden = if inset
				then function(): boolean
					return (require("@app/screens/shell/view") :: any).expanded:get() == true
				end
				else nil,
			overflow = if inset then "hidden" else nil,
			ui.div { id = "settings-drag", h = if inset then bar else TITLE_H, w_full = true, shrink = 0, window_drag = true },
			ui.scroll {
				w_full = true,
				grow = 1,
				min_h = 0,
				fade = { 16, 16 },
				fade_overflow = true,
				offset = shown,
				ref = view,
				on_wheel = scrolled,
				ui.column {
					id = "settings-page",
					hook = "settings.page",
					on_resize = function(size)
						laid_out(size.h)
					end,
					w_full = true,
					px = "$space.6",
					pt = "$space.5",
					pb = "$space.8",
					items = "center",
					ui.presence(function(): string
						local id = route.current:get().page
						if id and M.page(id) then
							return id
						end
						for _, first in order:get() do
							if pages[first] then
								return first
							end
						end
						return ""
					end, function(id: string): Node
						if id == "" then
							return ui.div {}
						end
						local page = M.page(id) :: Page
						return ui.column {
							w_full = true,
							items = "center",
							page.view(),
						}
					end, { w_full = true, items = "center" }),
				},
			},
		},
	}
end

return M
