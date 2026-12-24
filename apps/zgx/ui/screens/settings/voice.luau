-- Settings → Voice: dictation, as the shipping app's page has it (crates/ui dictation/model.rs): turning it on downloads the speech model the first time, then the

local host = require("@app/screens/settings/host")
local ds = require("@ds")
local toast = require("@ds/toast")
local Shortcut = require("@ds/shortcut_recorder")
local prefs = require("@app/screens/settings/prefs")
local people = require("@ds/people")
local search = require("@app/screens/settings/search")
local visits = require("@app/screens/settings/visits")
local keys = require("@app/screens/shell/keys")
local dictation = require("@app/screens/chat/dictation")
local nemo = require("@account/nemo")
local setup = require("@app/screens/voice_setup")
local services = require("@app/screens/settings/voice_services")

local M = {}

M.ID = "voice"
M.TITLE = "Voice"
local SHORTCUT = "shell.dictate"
local NEMO_SHORTCUT = "shell.talk_to_nemo"

search.index(M.ID, ui.t("settings.voice.title"), ui.t("settings.voice.terms"), {
	{ key = "dictation", title = ui.t("settings.voice.dictation.label"), about = ui.t("settings.voice.dictation.description") },
	{ key = "microphone", title = ui.t("settings.voice.microphone") },
	{ key = "shortcut", title = ui.t("settings.voice.shortcut.label"), about = ui.t("settings.voice.shortcut.description") },
	{ key = "nemo_shortcut", title = ui.t("settings.voice.nemo.shortcut") },
	{ key = "model", title = ui.t("settings.voice.model.title") },
	{ key = "words", title = ui.t("settings.voice.words.title"), about = ui.t("settings.voice.words.description") },
	{ key = "nemo_voice", title = ui.t("settings.voice.nemo.title") },
	{ key = "nemo_speaks", title = ui.t("settings.voice.nemo.speaks.label"), about = ui.t("settings.voice.nemo.speaks.description") },
	{ key = "voice_hears", title = ui.t("settings.voice.nemo.hears.label") },
	services.ENTRIES[1],
	services.ENTRIES[2],
})

local models = ui.state("settings_voice_models", {} :: { any })
local supported = ui.state("settings_voice_supported", true)
local function chosen(): any?
	local list, want = models:get(), prefs.dictation_model:get()
	for _, m in list do
		if m.id == want then return m end
	end
	return list[1]
end
local installed = ui.computed(function(): boolean
	local m = chosen()
	return m ~= nil and m.installed
end)
local size = ui.computed(function(): number
	local m = chosen()
	return if m then m.size else 0
end)
local on = ui.state("settings_voice_on", false)

local function refresh()
	setup.refresh_voice()
	setup.refresh_services()
	host.call("dictation.call", { op = "status" }):after(function(s: any)
		ui.batch(function()
			models:set(s.models or {})
			supported:set(s.supported ~= false)
		end)
	end, function() end)
	setup.find_microphones()
end
local function refused(err: any)
	toast.show {
		title = ui.t("settings.voice.couldnt"):get(),
		body = if type(err) == "table" and err.message then tostring(err.message) else nil,
		tone = "warning",
	}
end
local function mb(bytes: number): string
	return string.format("%.0f", bytes / 1e6)
end
local function weight(bytes: number): string
	return if bytes >= 1e9
		then ui.t("settings.voice.model.gb", { n = string.format("%.1f", bytes / 1e9) }):get()
		else ui.t("settings.voice.model.mb", { n = mb(bytes) }):get()
end

local fetching = ui.state("settings_voice_fetching", "")
local switching = ui.state("settings_voice_switching", false)
local usable = ui.computed(function(): boolean
	if installed:get() or prefs.voice_listen:get() ~= "" then return true end
	if prefs.dictation_upgrade:get() == "" then return false end
	for _, m in models:get() do
		if m.installed then return true end
	end
	return false
end)
local function replacing(): boolean
	local id, d = prefs.dictation_upgrade:get(), dictation.download:get()
	return id ~= "" and not (d.id == id and d.phase == "download_failed")
end
ui.effect(function()
	local now = (prefs.dictation:get() and (usable:get() or replacing())) or (switching:get() and fetching:get() ~= "")
	if on:peek() ~= now then
		on:set(now)
	end
end)
ui.effect(function()
	local s = dictation.download:get()
	if s.phase == "downloading" and s.id and fetching:peek() == "" then
		fetching:set(s.id)
	end
	local id = fetching:peek()
	if s.phase == "downloading" or id == "" then
		return
	end
	ui.batch(function()
		fetching:set("")
		switching:set(false)
		if s.upgrade then
			return
		elseif s.phase == "ready" then
			prefs.dictation_model:set(id)
			prefs.dictation:set(true)
		elseif s.phase == "download_failed" then
			refused({ message = s.error })
		end
	end)
	refresh()
end)
local function download(id: string, from_switch: boolean?)
	ui.batch(function()
		fetching:set(id)
		switching:set(from_switch == true)
	end)
	host.call("dictation.call", { op = "download", model = id }):after(function() end, function(err: any)
		ui.batch(function()
			fetching:set("")
			switching:set(false)
		end)
		refused(err)
	end)
end
local function cancel_download()
	host.call("dictation.call", { op = "cancel_download" }):after(function() end, refused)
end
local function flip(want: boolean)
	local m = chosen()
	local upgrading = prefs.dictation_upgrade:peek() ~= ""
	if fetching:peek() ~= "" and (switching:peek() or upgrading) and not want then
		cancel_download()
		if upgrading then
			prefs.dictation:set(false)
		end
	elseif usable:peek() or not want then
		prefs.dictation:set(want)
	elseif m then
		download(m.id, true)
	end
end
local function remove(id: string)
	host.call("dictation.call", { op = "remove", model = id }):after(function()
		local list = table.clone(models:peek())
		for i, m in list do
			if m.id == id then
				list[i] = table.clone(m)
				list[i].installed, list[i].present = false, false
			end
		end
		ui.batch(function()
			local was = chosen()
			models:set(list)
			if was and was.id == id then
				local other: any = nil
				for _, m in list do
					if m.installed then other = m; break end
				end
				if other then
					prefs.dictation_model:set(other.id)
				elseif prefs.voice_listen:peek() == "" then
					prefs.dictation:set(false)
				end
			end
		end)
	end, refused)
end

local function row(key: string, props: any): Node
	return search.anchor(key, ds.Settings.Row(props))
end
local function about(m: any): string
	if not supported:get() then
		return ui.t("settings.voice.model.unsupported"):get()
	end
	return ui.t(if m.slow then "settings.voice.model.about_slow" else "settings.voice.model.about", { size = weight(m.size), n = #(m.languages or {}) }):get()
end
local function spoken(m: any): string
	local names = {}
	for _, code in m.languages or {} do
		if code ~= "" then
			table.insert(names, ui.t(`settings.voice.language.{code}`):get())
		end
	end
	table.sort(names)
	return table.concat(names, ui.t("settings.voice.model.separator"):get())
end
local function model_action(m: () -> any?): Node
	local function getting(): boolean
		local now = m()
		return now ~= nil and fetching:get() == now.id
	end
	return ui.row {
		gap = "$space.2",
		ui.show(getting, ds.Button { ui.t("common.cancel"), tone = "secondary", size = "sm", on_click = cancel_download }),
		ui.show(function(): boolean
			local now = m()
			return now ~= nil and not getting() and not now.installed and supported:get()
		end, ds.Button {
			ui.t("settings.voice.model.download"), tone = "secondary", size = "sm",
			disabled = function(): boolean return fetching:get() ~= "" end,
			on_click = function() download(m().id) end,
		}),
		ui.show(function(): boolean
			local now = m()
			return now ~= nil and not getting() and (now.installed or now.present == true)
		end, ds.Button {
			ui.t("settings.voice.model.remove"), tone = "secondary", size = "sm",
			on_click = function() remove(m().id) end,
		}),
	}
end
local function progress(m: any): string?
	local s = dictation.download:get()
	if fetching:get() ~= m.id or s.phase ~= "downloading" then
		return nil
	end
	return ui.t("settings.voice.model.downloading", { done = weight(s.bytes or 0), total = weight(s.total or m.size) }):get()
end

local function holds(): string
	local m = chosen()
	return if m and m.memory then weight(m.memory) else ""
end
local function name(): string
	local m = chosen()
	return if m then m.name else ""
end
local keep_choices = {
	{ value = 0, key = "settings.voice.keep.instant" },
	{ value = 15, key = "settings.voice.keep.s15" },
	{ value = 60, key = "settings.voice.keep.m1" },
	{ value = 300, key = "settings.voice.keep.m5" },
	{ value = 900, key = "settings.voice.keep.m15" },
	{ value = 3600, key = "settings.voice.keep.h1" },
	{ value = -1, key = "settings.voice.keep.always" },
}
local cleans = ui.computed(function(): boolean
	local m = chosen()
	return m ~= nil and m.installed and m.clean == true
end)
local function keep_row(): Node
	return ui.show(installed, ds.Settings.Group {
		ui.show(cleans, ds.Settings.Row {
			label = ui.t("settings.voice.clean.label"),
			description = ui.t("settings.voice.clean.description"),
			control = ds.Switch { value = prefs.dictation_clean, label = ui.t("settings.voice.clean.label") },
		}),
		ds.Settings.Row {
			label = ui.t("settings.voice.keep.label"),
			description = function(): string
				return ui.t("settings.voice.keep.description", { name = name(), memory = holds() }):get()
			end,
			control = ds.Select {
				value = prefs.dictation_keep,
				name = ui.t("settings.voice.keep.label"),
				options = function(): { any }
					local list = {}
					for _, c in keep_choices do
						table.insert(list, { value = c.value, label = ui.t(c.key):get() })
					end
					return list
				end,
				w = 200,
			},
		},
	})
end

local ROUND = { moondream = true }
local function marks(list: { string }, size: number): Node
	local overlap = math.floor(size * 0.3)
	local cut = { x = size - overlap + size / 2, r = size / 2 + 1.5 }
	local items: { Node } = {}
	for i, name in list do
		local whole = ROUND[name] == true
		local held: { [any]: any } = {
			w = size,
			h = size,
			shrink = 0,
			rounded = "$radius.full",
			overflow = "hidden",
			items = "center",
			justify = "center",
			bg = if whole then nil else "$zeron.mark.bg",
			border = if whole then nil else 1,
			border_color = if whole then nil else "$zeron.mark.border",
			ds.Mark { name = name, size = if whole then size else size * 0.62, bare = true },
		}
		if i < #list then
			people.cut_into(held, size, cut)
		end
		table.insert(items, ui.div {
			shrink = 0,
			ml = if i == 1 then 0 else ui.raw(-overlap, "marks overlap by a third, as faces do"),
			ui.column(held),
		})
	end
	return ui.row { shrink = 0, items = "center", table.unpack(items) }
end
local function lead(m: () -> any): Node?
	local list = m().marks or {}
	if #list == 0 then return nil end
	local size = 32
	return ui.row {
		w = ui.raw(2 * size - math.floor(size * 0.3), "two overlapping marks, on every row"),
		shrink = 0,
		marks(list, size),
	}
end

local function model_rows(): Node
	return search.anchor("model", ds.Settings.Section {
		title = ui.t("settings.voice.model.title"),
		ds.Settings.Each(models, function(_, _, now: any): Node
			local function m(): any return now:get() end
			local function in_use(): boolean
				local active = chosen()
				return active ~= nil and active.id == m().id and m().installed
			end
			return ds.Settings.Row {
				lead = lead(m),
				label = function(): string return m().name end,
				badge = ui.show(in_use, ds.Badge { ui.t("settings.voice.model.in_use"), size = "sm" }),
				description = function(): string return progress(m()) or about(m()) end,
				detail = function(): string? return spoken(m()) end,
				control = ui.row {
					gap = "$space.2",
					items = "center",
					ui.show(function(): boolean return m().installed and not in_use() end, ds.Button {
						ui.t("settings.voice.model.use"), tone = "secondary", size = "sm",
						on_click = function() prefs.dictation_model:set(m().id) end,
					}),
					model_action(m),
				},
			}
		end, { key = function(m: any): string return m.id end }),
		keep_row(),
	})
end

local function shortcut_row(key: string, id: string, label: string, description: string): Node
	return row(key, {
		label = ui.t(label),
		description = ui.t(description),
		control = Shortcut.Recorder {
			value = function(): string
				return keys.combo(id)
			end,
			label = ui.t(label) :: any,
			on_change = function(combo: string)
				local owner = keys.owner(combo, id)
				local taken = if owner then keys.get(owner) else nil
				if owner then
					refused({ message = ui.t("settings.shortcuts.taken", { keys = Shortcut.shown(combo), name = if taken then keys.title(taken) else owner }):get() })
					return
				end
				keys.bind(id, combo)
			end,
		},
	})
end

local function words(): Node
	return search.anchor("words", ds.Settings.Section {
		title = ui.t("settings.voice.words.title"),
		description = ui.t("settings.voice.words.description"),
		ds.TextArea {
			value = prefs.voice_words,
			label = ui.t("settings.voice.words.label"),
			placeholder = ui.t("settings.voice.words.placeholder"),
			hint = ui.t("settings.voice.words.hint"),
			rows = 3,
			max_rows = 8,
			w_full = true,
		},
	})
end

local function getting_nemo(): boolean
	return nemo.voice_download:get().phase == "downloading"
end
local nemo_was = nemo.voice_download:peek().phase
ui.effect(function()
	local d = nemo.voice_download:get()
	local was = nemo_was
	nemo_was = d.phase
	if was ~= "downloading" or d.phase == was then
		return
	end
	if d.phase == "failed" then
		refused({ message = d.error })
	elseif d.phase == "ready" and d.voice then
		-- Whoever downloads a voice wants to hear it.
		for _, v in (setup.voice:peek() or {}).voices or {} do
			if v.id == d.voice then
				prefs.nemo_voices[v.language]:set(v.id)
			end
		end
	end
	setup.refresh_voice()
end)
local function speech(args: any)
	host.call("speech.call", args):after(setup.refresh_voice, refused)
end

-- The voice being tried.
local trying = ui.state("settings_nemo_trying", "")
ui.effect(function()
	local phase = nemo.speaking:get().phase
	if phase == "quiet" or phase == "failed" then
		trying:set("")
	end
end)
local function try(id: string)
	if trying:peek() == id then
		host.call("speech.call", { op = "stop" }):after(function() end, function() end)
		trying:set("")
		return
	end
	host.call("speech.call", { op = "hear", voice = id }):after(function()
		trying:set(id)
	end, refused)
end

local MANNERS = { low = "settings.voice.nemo.low", high = "settings.voice.nemo.high" }
local ACCENTS = { british = "settings.voice.nemo.british", scottish = "settings.voice.nemo.scottish" }
local function voice_row(now: any): Node
	local function v(): any
		return now:get()
	end
	local function coming(): boolean
		return getting_nemo() and nemo.voice_download:get().voice == v().id
	end
	local function button(label: string | (() -> string), shown: () -> boolean, run: () -> ()): Node
		return ui.show(shown, ds.Button {
			if type(label) == "string" then ui.t(label) else label,
			tone = "secondary",
			size = "sm",
			on_click = run,
		})
	end
	return ds.Settings.Row {
		label = function(): string return v().name end,
		badge = ui.show(function(): boolean return v().in_use and v().installed end, ds.Badge { ui.t("settings.voice.model.in_use"), size = "sm" }),
		description = function(): string
			local it, d = v(), nemo.voice_download:get()
			if coming() then
				return ui.t("settings.voice.model.downloading", { done = weight(d.bytes or 0), total = weight(d.total or it.size) }):get()
			end
			local words = { ui.t(MANNERS[it.manner]):get() }
			if it.accent then
				table.insert(words, ui.t(ACCENTS[it.accent]):get())
			end
			table.insert(words, weight(it.size))
			return table.concat(words, " · ")
		end,
		detail = function(): string? return v().credit end,
		control = ui.row {
			gap = "$space.2",
			button(function(): string
				return ui.t(if trying:get() == v().id then "settings.voice.nemo.stop" else "settings.voice.nemo.listen"):get()
			end, function() return true end, function() try(v().id) end),
			button("common.cancel", coming, function() speech({ op = "cancel_download" }) end),
			button("settings.voice.model.download", function(): boolean
				return not v().installed and not getting_nemo()
			end, function() speech({ op = "download", voice = v().id }) end),
			button("settings.voice.model.use", function(): boolean
				return v().installed and not v().in_use
			end, function() prefs.nemo_voices[v().language]:set(v().id) end),
			button("settings.voice.model.remove", function(): boolean
				return v().removable and not getting_nemo()
			end, function() speech({ op = "remove", voice = v().id }) end),
		},
	}
end
local function voices_of(language: string): Node
	local list = ui.computed(function(): { any }
		local out = {}
		for _, v in (setup.voice:get() or {}).voices or {} do
			if v.language == language then
				table.insert(out, v)
			end
		end
		return out
	end)
	return ui.show(function(): boolean
		local only, now = prefs.nemo_speaks:get(), setup.voice:get()
		return now ~= nil and now.supported and (only == "" or only == language)
	end, ds.Settings.Section {
		title = ui.t(`settings.voice.nemo.voices_{language}`),
		ds.Settings.Each(list :: any, function(_, _, now: any): Node
			return voice_row(now)
		end, { key = function(v: any): string return v.id end }),
	})
end
local function speak(language: string)
	host.call("nemo.set_language", language):after(function() end, function(err: any)
		prefs.nemo_speaks:set("")
		refused(err)
	end)
end
local function nemo_voice(): Node
	local function told(): boolean
		if prefs.voice_listen:get() ~= "" then
			return true
		end
		local m = chosen()
		return m ~= nil and m.takes_language == true
	end
	return ui.column {
		w_full = true,
		gap = "$space.6",
		search.anchor("nemo_voice", ds.Settings.Section {
			title = ui.t("settings.voice.nemo.title"),
			ds.Settings.Group {
				row("nemo_speaks", {
					label = ui.t("settings.voice.nemo.speaks.label"),
					description = function(): string
						local now = setup.voice:get()
						return ui.t(if now and not now.supported then "settings.voice.nemo.unsupported" else "settings.voice.nemo.speaks.description"):get()
					end,
					control = ds.Select {
						value = prefs.nemo_speaks,
						name = ui.t("settings.voice.nemo.speaks.label"),
						on_change = speak,
						options = function(): { any }
							return {
								{ value = "", label = ui.t("settings.voice.nemo.speaks.auto"):get() },
								{ value = "fr", label = ui.t("settings.voice.nemo.french"):get() },
								{ value = "en", label = ui.t("settings.voice.nemo.english"):get() },
							}
						end,
						w = 200,
					},
				}),
				row("voice_hears", {
					label = ui.t("settings.voice.nemo.hears.label"),
					description = function(): string
						return ui.t(if told() then "settings.voice.nemo.hears.description" else "settings.voice.nemo.hears.tells", { name = name() }):get()
					end,
					control = ui.div {
						opacity = function()
							return if told() then 1 else "$zeron.disabled"
						end,
						disabled = function(): boolean
							return not told()
						end,
						ds.Select {
							value = prefs.voice_hears,
							name = ui.t("settings.voice.nemo.hears.label"),
							options = function(): { any }
								local list, m = {}, chosen()
								for _, code in if m then m.languages or {} else {} do
									table.insert(list, { value = code, label = ui.t(`settings.voice.language.{code}`):get() })
								end
								table.sort(list, function(a, b) return a.label < b.label end)
								table.insert(list, 1, { value = "", label = ui.t("settings.voice.nemo.hears.auto"):get() })
								return list
							end,
							w = 200,
						},
					},
				}),
			},
		}),
		voices_of("fr"),
		voices_of("en"),
	}
end

function M.view(): Node
	visits.once(M.ID, refresh)
	return ds.Settings.Page {
		title = ui.t("settings.voice.title"),
		description = function(): string
			local away = setup.service(prefs.voice_listen:get())
			return if away then ui.t("settings.voice.description_away", { name = away.name }):get() else ui.t("settings.voice.description"):get()
		end,
		ds.Settings.Section {
			ds.Settings.Group {
				row("dictation", {
					label = ui.t("settings.voice.dictation.label"),
					description = function(): string
						if not supported:get() and prefs.voice_listen:get() == "" then
							return ui.t("settings.voice.model.unsupported"):get()
						elseif not usable:get() then
							return ui.t("settings.voice.dictation.needs_download", { total = weight(size:get()) }):get()
						end
						return ui.t("settings.voice.dictation.description"):get()
					end,
					control = ds.Switch { value = on, label = ui.t("settings.voice.dictation.label"), on_change = flip },
				}),
				search.anchor(
					"microphone",
					ui.div {
						w_full = true,
						-- Nemo listens with it too, dictation on or off.
						opacity = function()
							return if on:get() or usable:get() then 1 else "$zeron.disabled"
						end,
						disabled = function()
							return not (on:get() or usable:get())
						end,
						ds.Settings.Row {
							label = ui.t("settings.voice.microphone"),
							control = ds.Select { value = prefs.dictation_input, options = setup.microphones, name = ui.t("settings.voice.microphone"), w = 200 },
						},
					}
				),
				shortcut_row("shortcut", SHORTCUT, "settings.voice.shortcut.label", "settings.voice.shortcut.description"),
				shortcut_row("nemo_shortcut", NEMO_SHORTCUT, "settings.voice.nemo.shortcut", "settings.voice.nemo.shortcut_description"),
			},
		},
		nemo_voice(),
		services.view(),
		model_rows(),
		words(),
	}
end

return M
