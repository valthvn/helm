-- Nemo's ears and voice: one download for both, and a microphone to try meanwhile.

local ds = require("@ds")
local VoiceWave = require("@ds/voice_wave")
local progress = require("@ds/progress")
local host = require("@app/screens/settings/host")
local prefs = require("@app/screens/settings/prefs")
local setup = require("@app/screens/voice_setup")
local state = require("./state")
local Onboarding = ds.Onboarding

export type Props = { on_back: () -> (), on_continue: () -> () }

local levels = ui.shared("dictation_levels", {} :: { number })
local trial = ui.shared("microphone_trial", { phase = "off", heard = false } :: { phase: string, heard: boolean? })
local problem = ui.state("onboarding_microphone_problem", nil :: string?)

local function gb(bytes: number): string
	return if bytes >= 1e9
		then ui.t("settings.voice.model.gb", { n = string.format("%.1f", bytes / 1e9) }):get()
		else ui.t("settings.voice.model.mb", { n = string.format("%.0f", bytes / 1e6) }):get()
end

local function trying(): boolean
	return trial:get().phase == "listening"
end
local function try()
	problem:set(nil)
	local device = prefs.dictation_input:peek()
	host.call("dictation.call", { op = "try", device = if device == "system" then nil else device }):after(function() end, function(err: any)
		local why = if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
		problem:set(why)
	end)
end
local function stop()
	host.call("dictation.call", { op = "try_end" }):after(function() end, function() end)
end

local function download(): Node
	local function is(phase: string): () -> boolean
		return function()
			return setup.phase:get() == phase
		end
	end
	return ui.column {
		w_full = true,
		ds.Settings.Row {
			label = ui.t("onboarding.voice.download.label"),
			description = function(): string
				local phase = setup.phase:get()
				local got, all = setup.bytes()
				if phase == "looking" then
					return ui.t("onboarding.voice.download.looking"):get()
				elseif phase == "unsupported" then
					return ui.t("onboarding.voice.download.unsupported"):get()
				elseif phase == "ready" then
					return ui.t("onboarding.voice.download.ready"):get()
				elseif phase == "failed" then
					return ui.t("onboarding.voice.download.failed"):get()
				elseif phase == "downloading" then
					return ui.t("onboarding.voice.download.downloading", { done = gb(got), total = gb(all) }):get()
				end
				return ui.t("onboarding.voice.download.off", { total = gb(all) }):get()
			end,
			detail = function(): string?
				return if setup.phase:get() == "failed" then setup.error() else nil
			end,
			control = ui.row {
				ui.show(is("off"), ds.Button { ui.t("settings.voice.model.download"), tone = "primary", size = "sm", on_click = setup.begin }),
				ui.show(is("failed"), ds.Button { ui.t("onboarding.voice.download.again"), tone = "primary", size = "sm", on_click = setup.begin }),
				ui.show(is("downloading"), ds.Button { ui.t("common.cancel"), tone = "secondary", size = "sm", on_click = setup.cancel }),
				ui.show(is("ready"), ui.div { color = "$zeron.tone.success.ink", ds.Icon { name = "check-circle", size = 16 } }),
			},
		},
		ui.show(
			is("downloading"),
			ui.div {
				w_full = true,
				px = "$space.4",
				pb = "$space.4",
				progress.ProgressBar { value = setup.part, label = ui.t("onboarding.voice.download.label"), w_full = true },
			}
		),
	}
end

local function microphone(): Node
	-- The microphone tried is the one shown.
	local tried = prefs.dictation_input:peek()
	ui.effect(function()
		local now = prefs.dictation_input:get()
		if now ~= tried then
			tried = now
			problem:set(nil)
			if trial:peek().phase == "listening" then
				try()
			end
		end
	end)
	ui.on_cleanup(function()
		if trial:peek().phase == "listening" then
			stop()
		end
	end)
	return ui.column {
		w_full = true,
		ds.Settings.Row {
			label = ui.t("settings.voice.microphone"),
			control = ds.Select {
				value = prefs.dictation_input,
				options = setup.microphones,
				name = ui.t("settings.voice.microphone"),
				w = 220,
			},
		},
		ds.Settings.Rule(),
		ds.Settings.Row {
			label = ui.t("onboarding.voice.try.label"),
			description = function(): string
				local why, now = problem:get(), trial:get()
				if why then
					return if why == "busy"
						then ui.t("shell.nemo.call.busy"):get()
						elseif why == "asked" then ui.t("onboarding.voice.try.asked"):get()
						elseif string.find(why, "No microphone", 1, true) then ui.t("onboarding.voice.try.none"):get()
						else why
				elseif now.phase == "lost" then
					return ui.t("onboarding.voice.try.lost"):get()
				elseif now.heard then
					return ui.t("onboarding.voice.try.heard"):get()
				end
				return ui.t(if now.phase == "listening" then "onboarding.voice.try.speak" else "onboarding.voice.try.hint"):get()
			end,
			control = ui.row {
				gap = "$space.3",
				items = "center",
				ui.show(trying, ui.div {
					id = "microphone-wave",
					w = 120,
					h = VoiceWave.H,
					relative = true,
					overflow = "hidden",
					aria_hidden = true,
					VoiceWave.VoiceWave { levels = levels, phase = ui.computed(function(): string
						return trial:get().phase
					end) },
				}),
				ds.Button {
					function(): string
						return ui.t(if trying() then "onboarding.voice.try.stop" else "onboarding.voice.try.start"):get()
					end,
					id = "try-microphone",
					tone = "secondary",
					size = "sm",
					on_click = function()
						if trial:peek().phase == "listening" then
							stop()
						else
							try()
						end
					end,
				},
			},
		},
	}
end

return function(props: Props): Node
	state.once_a_visit("voice", function()
		setup.refresh()
		setup.find_microphones()
	end)
	local function on_its_way(): boolean
		local phase = setup.phase:get()
		return phase == "downloading" or phase == "ready"
	end
	return Onboarding.ScrollStep {
		place = "voice",
		back = Onboarding.Back { on_click = props.on_back },
		aside = ui.show(function(): boolean
			return not on_its_way()
		end, Onboarding.Quiet { label = ui.t("onboarding.voice.skip") :: any, on_click = props.on_continue }),
		continue = {
			label = ui.t("common.continue") :: any,
			disabled = function(): boolean
				return not on_its_way()
			end,
			on_click = props.on_continue,
		},
		form = {
			measure = Onboarding.LIST_MEASURE,
			title = ui.t("onboarding.voice.title") :: any,
			body = ui.t("onboarding.voice.body") :: any,
		},
		ds.Settings.Group { download() },
		ds.Settings.Group { microphone() },
	}
end
