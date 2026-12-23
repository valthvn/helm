--!strict

local ds = require("@ds")
local state = require("@app/screens/plugins/state")
local words = require("@app/screens/plugins/words")
local plugin_settings = require("@app/screens/plugins/settings")

local M = {}

local tab = ui.state("plugins_tab", "installed")
local query = ui.state("plugins_query", "")
local removing = ui.state("plugins_removing", nil :: string?)
local removing_open = ui.state("plugins_removing_open", false)
local naming = ui.state("plugins_naming", false)
local new_name = ui.state("plugins_new_name", "")
local installing = ui.state("plugins_installing", false)
local install_link = ui.state("plugins_install_link", "")
local install_busy = ui.state("plugins_install_busy", false)
local updating = ui.state("plugins_updating", nil :: string?)
local checked_at = ui.state("plugins_checked_at", 0)

local function package_filter(): { any }
	return { { ui.t("plugins.page.package_filter"):get(), { "zeron-plugin" } } }
end

local function failed(title: string | Message): (err: any) -> ()
	return function(err: any)
		local message = if type(err) == "table" and err.message then tostring(err.message) else nil
		ds.toast.show {
			title = title,
			body = if message then words.failure(message) else nil,
			tone = "warning",
		}
	end
end

local function settled(plain: string, versioned: string): (done: any) -> ()
	return function(done: any)
		if type(done) ~= "table" or type(done.plugin) ~= "table" then
			return
		end
		if done.waiting then
			return
		end
		local name = done.plugin.name or done.plugin.id
		local version = if type(done.plugin.version) == "string" and done.plugin.version ~= "" then done.plugin.version else nil
		ds.toast.show {
			title = if version then ui.t(versioned, { name = name, version = version }) else ui.t(plain, { name = name }),
			tone = "success",
		}
	end
end

local function install(from: { path: string?, url: string? })
	local p: any = state.install(from)
	if p == nil then
		installing:set(false)
		return
	end
	install_busy:set(true)
	p:after(function(done: any)
		install_busy:set(false)
		installing:set(false)
		install_link:set("")
		settled("plugins.page.installed_toast", "plugins.page.installed_toast_version")(done)
	end, function(err: any)
		install_busy:set(false)
		failed(ui.t("plugins.page.couldnt_install"))(err)
	end)
end

local function choose_file()
	if install_busy:peek() then
		return
	end
	ui.task(function()
		local files = ui.open_files({ title = ui.t("plugins.page.install_title"):get(), filters = package_filter() }):await()
		local file = files and files[1]
		if file then
			install { path = file.path }
		end
	end)
end

local function update(id: string, name: string)
	updating:set(id)
	local p: any = state.update(id)
	if p == nil then
		updating:set(nil)
		return
	end
	p:after(function(done: any)
		updating:set(nil)
		settled("plugins.page.updated_toast", "plugins.page.updated_toast_version")(done)
	end, function(err: any)
		updating:set(nil)
		failed(ui.t("plugins.page.couldnt_update", { name = name }))(err)
	end)
end

local function check_updates()
	if os.time() - checked_at:peek() <= 600 then
		return
	end
	checked_at:set(os.time())
	local p: any = state.check_updates()
	if p ~= nil then
		p:after(function(_: any) end, function(_: any) end)
	end
end

local function matches(p: state.Item, q: string): boolean
	if q == "" then
		return true
	end
	local hay = string.lower(`{p.name} {p.description or ""} {words.author(p)}`)
	return string.find(hay, q, 1, true) ~= nil
end

local found = ui.computed(function(): { state.Item }
	local q = string.lower(query:get())
	local mine = tab:get() == "yours"
	local out: { state.Item } = {}
	for _, p in state.list:get() do
		if (not mine or p.own or p.author.kind == "you") and matches(p, q) then
			table.insert(out, p)
		end
	end
	return out
end)

local function count(which: string): () -> number
	return function(): number
		local n = 0
		for _, p in state.list:get() do
			if which == "installed" or p.own or p.author.kind == "you" then
				n += 1
			end
		end
		return n
	end
end

local function kind(p: state.Item): string
	if p.failed then
		return "broken"
	elseif p.status == "off" and #(p.ask or {}) > 0 then
		return "review"
	elseif p.status == "on" or p.status == "off" then
		return "switch"
	elseif p.status == "pending" or p.status == "tampered" then
		return "review"
	end
	return "broken"
end

local SETTLE_MS = 260

local Control = ui.component(function(props: { now: State<any> }): Node
	local now = props.now
	local on = ui.use_state(now:peek().status == "on")
	ui.effect(function()
		local want = now:get().status == "on"
		if on:peek() ~= want then
			on:set(want)
		end
	end)
	local function remove()
		removing:set(now:peek().id)
		removing_open:set(true)
	end
	return ui.row {
		gap = "$space.2",
		items = "center",
		ui.div {
			w = function(): number
				return (ui.theme.get("zeron.icon_button.sm") :: number?) or 22
			end,
			shrink = 0,
			ui.show(function(): boolean
				return plugin_settings.has(now:get().id)
			end, ds.IconButton {
			icon = "settings-minimalistic",
			label = function(): string
				return ui.t("plugins.page.settings_of", { name = now:get().name }):get()
			end,
			size = "sm",
			tone = "quiet",
			on_click = function()
				plugin_settings.open(now:peek().id)
			end,
		}),
		},
		ui.switch(function(): string
			return kind(now:get())
		end, {
			switch = ds.Switch {
				value = on,
				label = function(): string
					return now:get().name
				end,
				on_change = function(value: boolean)
					local id, name = now:peek().id, now:peek().name
					ui.after(SETTLE_MS, function()
						if on:peek() ~= value then
							return
						end
						local p: any = state.set_off(id, not value)
						if p ~= nil then
							p:after(function(_: any) end, function(err: any)
								on:set(now:peek().status == "on")
								failed(ui.t("plugins.page.couldnt_switch", { name = name }))(err)
							end)
						end
					end)
				end,
			},
			review = ds.Button {
				tone = "accent",
				size = "sm",
				on_click = function()
					state.review(now:peek().id)
				end,
				ui.t("plugins.page.review"),
			},
			broken = ds.Button {
				tone = "secondary",
				size = "sm",
				on_click = function()
					state.open_folder(now:peek().id)
				end,
				ui.t("plugins.page.show_folder"),
			},
		}),
		ds.IconButton {
			icon = "trash-bin-minimalistic",
			label = function(): string
				local name = now:get().name
				return if now:get().builtin
					then ui.t("plugins.page.builtin", { name = name }):get()
					else ui.t("plugins.page.remove_named", { name = name }):get()
			end,
			size = "sm",
			tone = "quiet",
			disabled = function(): boolean
				return now:get().builtin == true
			end,
			on_click = function()
				if not now:peek().builtin then
					remove()
				end
			end,
		},
	}
end)

local UpdateLink = ui.component(function(props: { now: State<any> }): Node
	local now = props.now
	local function busy(): boolean
		return updating:get() == now:get().id
	end
	return ui.show(function(): boolean
		local it: any = now:get()
		return type(it.update) == "table" and it.update.refused == nil and not it.builtin and kind(it) ~= "broken"
	end, ui.row {
		role = "button",
		label = ui.t("plugins.page.update"),
		focusable = function(): boolean
			return not busy()
		end,
		disabled = busy,
		shrink = 0,
		cursor = "pointer",
		color = "$text.primary",
		hover = { color = "$accent" },
		on_click = function()
			if not busy() then
				update(now:peek().id, now:peek().name)
			end
		end,
		ui.text {
			function(): string
				return if busy() then ui.t("plugins.page.updating"):get() else ui.t("plugins.page.update"):get()
			end,
			text_size = "$font.size.sm",
			line_height = "$font.line.sm",
			weight = "$font.weight.medium",
			underline = true,
			underline_offset = 4,
		},
	})
end)

local function row(p: state.Item, _i: number, now: State<any>): Node
	return ds.Settings.Row {
		label = function(): string
			return now:get().name
		end,
		description = function(): string
			local it = now:get()
			local problem = (it :: any).problem
			if type(problem) == "string" and problem ~= "" and it.status == "on" then
				return problem
			end
			return words.about(it)
		end,
		byline = function(): string
			return words.author(now:get())
		end,
		lead = words.tile(p, 32),
		detail = function(): string?
			local it = now:get()
			return words.grants(it) or words.update(it)
		end,
		detail_action = UpdateLink { now = now },
		truncate = true,
		control = ui.row {
			gap = "$space.3",
			items = "center",
			ui.show(function(): boolean
				return words.unverified(now:get())
			end, ds.Badge { ui.t("plugins.words.unverified"), tone = "warning", class = "plugin-unverified" }),
			ds.Badge {
				function(): string
					return now:get().version
				end,
				tone = "neutral",
				tabular = true,
			},
			Control { now = now },
		},
	}
end

local function none(which: string): Node
	return ds.EmptyState {
		icon = "widget",
		title = if which == "yours" then ui.t("plugins.page.none_yours") else ui.t("plugins.page.none"),
		body = ui.t("plugins.page.none_body"),
		size = "sm",
		action = {
			label = ui.t("plugins.page.show_plugins_folder"),
			on_click = function()
				state.open_folder(nil)
			end,
		},
	}
end

local function dialogs(): { Node }
	return {
		ds.Dialog {
			open = removing_open,
			title = ui.t("plugins.page.remove_title"),
			body = ui.t("plugins.page.remove_body"),
			tone = "danger",
			confirm = {
				label = ui.t("common.remove"),
				on_click = function()
					local id = removing:peek()
					removing:set(nil)
					if id then
						local p: any = state.remove(id)
						if p ~= nil then
							p:after(function(_: any) end, failed(ui.t("plugins.page.couldnt_remove")))
						end
					end
				end,
			},
		},
		ds.Dialog {
			open = naming,
			title = ui.t("plugins.page.new_title"),
			body = ui.t("plugins.page.new_body"),
			size = "sm",
			confirm = {
				label = ui.t("plugins.page.make_it"),
				on_click = function()
					local name = string.match(new_name:peek(), "^%s*(.-)%s*$") or ""
					if name ~= "" then
						state.new_plugin(name)
						tab:set("yours")
					end
				end,
			},
			ds.TextField {
				value = new_name,
				label = ui.t("plugins.page.name"),
				placeholder = ui.t("plugins.page.name_placeholder"),
				select_on_focus = true,
				w_full = true,
			},
		},
		ds.Dialog {
			open = installing,
			title = ui.t("plugins.page.install_dialog_title"),
			body = ui.t("plugins.page.install_dialog_body"),
			size = "sm",
			confirm = {
				label = ui.t("plugins.page.install"),
				keep_open = true,
				busy = function(): boolean
					return install_busy:get()
				end,
				on_click = function()
					local link = string.match(install_link:peek(), "^%s*(.-)%s*$") or ""
					if link ~= "" then
						install { url = link }
					end
				end,
			},
			ds.TextField {
				value = install_link,
				label = ui.t("plugins.page.link"),
				placeholder = "github.com/owner/plugin",
				select_on_focus = true,
				w_full = true,
			},
			ds.Button {
				id = "plugins-choose-file",
				tone = "secondary",
				size = "sm",
				disabled = function(): boolean
					return install_busy:get()
				end,
				on_click = choose_file,
				ui.t("plugins.page.choose_file"),
			},
		},
	}
end

function M.View(): Node
	ui.effect(check_updates)
	return ds.Settings.Catalog {
		title = ui.t("plugins.page.title"),
		description = ui.t("plugins.page.description"),
		search = { value = query, placeholder = ui.t("plugins.page.search") },
		tabs = {
			value = tab,
			label = ui.t("plugins.page.tabs"),
			options = {
				{ value = "installed", label = ui.t("plugins.page.installed"), count = count("installed") },
				{ value = "yours", label = ui.t("plugins.page.yours"), count = count("yours") },
			},
		},
		import = {
			label = ui.t("plugins.page.install_more"),
			on_click = function()
				installing:set(true)
			end,
		},
		status = function(): string
			return state.now:get().state
		end,
		states = {
			offline = function(): Node
				return ds.Callout {
					tone = "warning",
					title = ui.t("plugins.page.offline_title"),
					body = ui.t("plugins.page.offline_body"),
				}
			end,
		},
		found = found,
		row = row,
		key = function(p: state.Item): string
			return p.id
		end,
		none = none,
		overlays = dialogs(),
	}
end

return M
