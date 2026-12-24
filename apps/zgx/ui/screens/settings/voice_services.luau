-- Settings → Nemo and their voice: the services that can listen or speak instead of this computer, with the person's own key (src/voice_services.rs).

local host = require("@app/screens/settings/host")
local ds = require("@ds")
local toast = require("@ds/toast")
local prefs = require("@app/screens/settings/prefs")
local search = require("@app/screens/settings/search")
local nemo = require("@account/nemo")
local setup = require("@app/screens/voice_setup")

local M = {}

M.ENTRIES = {
	{ key = "voice_listen", title = ui.t("settings.voice.services.listen.label"), about = ui.t("settings.voice.services.description") },
	{ key = "voice_speak", title = ui.t("settings.voice.services.speak.label") },
}

local WHY = { key = true, right = true, quota = true, down = true, unreachable = true }
-- What a service answered, in the person's language.
local function words(name: string, why: any): string
	if type(why) == "table" and WHY[why.why] then
		return ui.t(`settings.voice.services.why.{why.why}`, { name = name }):get()
	end
	return if type(why) == "table" then tostring(why.detail or why.message or "") else tostring(why)
end
local function refused(name: string, why: any)
	toast.show { title = ui.t("settings.voice.couldnt"):get(), body = words(name, why), tone = "warning" }
end

-- The service whose key is being given.
local asked = ui.state("settings_voice_key_for", nil :: any)
local open = ui.state("settings_voice_key_open", false)
local key = ui.state("settings_voice_key", "")
local busy = ui.state("settings_voice_key_busy", false)
local problem = ui.state("settings_voice_key_problem", "")

local function ask_key(s: any)
	ui.batch(function()
		asked:set(s)
		key:set("")
		problem:set("")
		open:set(true)
	end)
end
-- A key isn't left behind in a closed dialog.
ui.effect(function()
	if not open:get() then
		key:set("")
	end
end)
local function save()
	local s = asked:peek()
	if busy:peek() or not s then
		return
	end
	busy:set(true)
	host.call("voice_services.set_key", { service = s.id, key = key:peek() }):after(function(r: any)
		busy:set(false)
		if r and r.ok then
			open:set(false)
			setup.refresh_services()
		else
			problem:set(words(s.name, r))
		end
	end, function(err: any)
		ui.batch(function()
			busy:set(false)
			problem:set(words(s.name, err))
		end)
	end)
end
local function forget(s: any)
	host.call("voice_services.forget", { service = s.id }):after(function()
		ui.batch(function()
			for _, chosen in { prefs.voice_listen, prefs.voice_speak } do
				if chosen:peek() == s.id then
					chosen:set("")
				end
			end
		end)
		setup.refresh_services()
	end, function(err: any)
		refused(s.name, err)
	end)
end

local function key_dialog(): Node
	return ds.Dialog {
		open = open,
		size = "sm",
		hold = function(): boolean
			return busy:get()
		end,
		title = function(): string
			return ui.t("settings.voice.services.key.title", { name = if asked:get() then asked:get().name else "" }):get()
		end,
		body = ui.t("settings.voice.services.key.body"),
		confirm = {
			label = ui.t("common.save"),
			keep_open = true,
			busy = function(): boolean
				return busy:get()
			end,
			disabled = function(): boolean
				return key:get() == ""
			end,
			on_click = save,
		},
		ds.TextField {
			value = key,
			label = ui.t("settings.voice.services.key.label"),
			password = true,
			autofocus = true,
			w_full = true,
			error = function(): string?
				return if problem:get() ~= "" then problem:get() else nil
			end,
			on_commit = save,
		},
		ds.Button {
			ui.t("settings.voice.services.key.get"),
			tone = "secondary",
			size = "sm",
			on_click = function()
				host.invoke("open_url", asked:peek().page)
			end,
		},
	}
end

local function choices(fits: (any) -> boolean): { any }
	local list = { { value = "", label = ui.t("settings.voice.services.here"):get() } }
	for _, s in setup.services:get() do
		if s.key and fits(s) then
			table.insert(list, { value = s.id, label = s.name })
		end
	end
	return list
end

-- The voices of the service that speaks.
local voices = ui.state("settings_voice_service_voices", {} :: { any })
local making = ui.state("settings_voice_service_making", false)
local function speaking(): any?
	return setup.service(prefs.voice_speak:get())
end
ui.effect(function()
	local s = speaking()
	voices:set({})
	if not s or not s.key then
		return
	end
	host.call("voice_services.voices", { service = s.id }):after(function(r: any)
		if prefs.voice_speak:peek() ~= s.id then
			return
		elseif r and r.voices then
			voices:set(r.voices)
		else
			refused(s.name, r)
		end
	end, function(err: any)
		refused(s.name, err)
	end)
end)
local function hear()
	local s = speaking()
	if not s or making:peek() then
		return
	end
	making:set(true)
	local language = prefs.nemo_speaks:peek()
	host.call("voice_services.hear", {
		service = s.id,
		voice = prefs.service_voices[s.id]:peek(),
		language = if language == "" then string.sub(tostring(ui.locale.current), 1, 2) else language,
	}):after(function(r: any)
		making:set(false)
		if not (r and r.ok) then
			refused(s.name, r)
		end
	end, function(err: any)
		making:set(false)
		refused(s.name, err)
	end)
end
local function voice_row(id: string): Node
	local function title(): string
		local s = setup.service(id)
		return ui.t("settings.voice.services.voice", { name = if s then s.name else "" }):get()
	end
	return ds.Settings.Row {
		label = title,
		control = ui.row {
			gap = "$space.2",
			items = "center",
			ds.Button {
				ui.t("settings.voice.nemo.listen"),
				tone = "secondary",
				size = "sm",
				busy = function(): boolean
					return making:get() or nemo.speaking:get().phase == "speaking"
				end,
				on_click = hear,
			},
			ds.Select {
				value = prefs.service_voices[id],
				name = title,
				options = function(): { any }
					local list = { { value = "", label = ui.t("settings.voice.services.usual"):get() } }
					for _, v in voices:get() do
						table.insert(list, { value = v.id, label = v.name })
					end
					return list
				end,
				w = 200,
			},
		},
	}
end

local function service_row(now: any): Node
	local function s(): any
		return now:get()
	end
	return ds.Settings.Row {
		label = function(): string return s().name end,
		badge = ui.show(function(): boolean
			return s().key and (prefs.voice_listen:get() == s().id or prefs.voice_speak:get() == s().id)
		end, ds.Badge { ui.t("settings.voice.model.in_use"), size = "sm" }),
		description = function(): string
			return ui.t(if s().speaks then "settings.voice.services.both" else "settings.voice.services.listens"):get()
		end,
		control = ui.row {
			gap = "$space.2",
			ds.Button {
				function(): string
					return ui.t(if s().key then "settings.voice.services.key.replace" else "settings.voice.services.key.add"):get()
				end,
				tone = "secondary",
				size = "sm",
				on_click = function() ask_key(s()) end,
			},
			ui.show(function(): boolean return s().key end, ds.Button {
				ui.t("settings.voice.services.key.forget"),
				tone = "secondary",
				size = "sm",
				on_click = function() forget(s()) end,
			}),
		},
	}
end

function M.view(): Node
	local setting_voices: { [string]: Node } = { none = ui.div {} }
	for id in prefs.service_voices do
		setting_voices[id] = voice_row(id)
	end
	return ui.column {
		w_full = true,
		ds.Settings.Section {
			title = ui.t("settings.voice.services.title"),
			description = ui.t("settings.voice.services.description"),
			ds.Settings.Group {
				search.anchor("voice_listen", ds.Settings.Row {
					label = ui.t("settings.voice.services.listen.label"),
					description = ui.t("settings.voice.services.listen.description"),
					control = ds.Select {
						value = prefs.voice_listen,
						name = ui.t("settings.voice.services.listen.label"),
						options = function(): { any }
							return choices(function() return true end)
						end,
						w = 200,
					},
				}),
				search.anchor("voice_speak", ds.Settings.Row {
					label = ui.t("settings.voice.services.speak.label"),
					description = ui.t("settings.voice.services.speak.description"),
					control = ds.Select {
						value = prefs.voice_speak,
						name = ui.t("settings.voice.services.speak.label"),
						options = function(): { any }
							return choices(function(s: any) return s.speaks end)
						end,
						w = 200,
					},
				}),
				ui.switch(function(): string
					local s = speaking()
					return if s and s.key then s.id else "none"
				end, setting_voices),
			},
			ds.Settings.Each(setup.services :: any, function(_, _, now: any): Node
				return service_row(now)
			end, { key = function(s: any): string return s.id end }),
		},
		key_dialog(),
	}
end

return M
