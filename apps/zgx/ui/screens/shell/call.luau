-- Talking to Nemo: hold the key or the microphone on their card, speak, let go. What was heard shows for a moment and can be cancelled, then it is sent, and the answer is said aloud as it is written (src/speech.rs).

local ds = require("@ds")
local VoiceWave = require("@ds/voice_wave")
local api = require("@account/nemo")
local glass = require("@ds/glass")
local dictation = require("@app/screens/chat/dictation")
local keys = require("@app/screens/shell/keys")
local locale = require("@ds/locale")
local prefs = require("@app/screens/settings/prefs")
local route = require("@app/screens/shell/route")
local store = require("@app/screens/chat/store")

local M = {}

M.KEY = "shell.talk_to_nemo"
local TARGET = "nemo"
-- Held for less is a press by mistake.
local TAP = 300
-- How long what was heard can be cancelled before it goes.
local GRACE = 2500
-- A conversation just opened isn't in the app's list at once.
local TRIES, AGAIN = 10, 300

type Heard = { text: string }
type Asked = { message: string, heard: string }

local heard = ui.state("nemo_heard", nil :: Heard?)
local asked = ui.state("nemo_asked", nil :: Asked?)
local combo_held = ui.state("nemo_combo_held", nil :: string?)
-- Set from the press until the microphone's own state tells.
local starting = ui.state("nemo_call_starting", false)
local since, held, tap = 0, false, false
-- The capture this waits for; its end can come before the answer to its start.
local serial = ui.state("nemo_call_serial", nil :: number?)

local function op(name: string)
	api.listen({ op = name }):after(function() end, function() end)
end

-- What the microphone is doing for Nemo: nil when it is off, or on for something else.
local mic = ui.computed(function(): string?
	local s = dictation.state:get()
	if s.target ~= TARGET then
		return if starting:get() then "starting" else nil
	end
	local p = s.phase
	if p == "starting" or p == "listening" then
		return p
	end
	return if p == "finalizing" or p == "late" then "finalizing" else (if starting:get() then "starting" else nil)
end)
M.phase = ui.computed(function(): string?
	return mic:get() or (if heard:get() then "heard" else nil)
end)

local function warn(title: string, body: string?, action: any?)
	ds.toast.show { key = "nemo-call", tone = "warning", title = title, body = body, action = action }
end
local function set_up(): any
	return {
		label = locale.s("shell.nemo.call.set_up"),
		run = function()
			route.settings("voice")
		end,
	}
end
local function words_of(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end
local function couldnt_listen(err: any)
	local why = words_of(err)
	if why == "no_model" then
		warn(locale.s("shell.nemo.call.no_model"), locale.s("shell.nemo.call.no_model_body"), set_up())
	elseif string.find(why, "No microphone", 1, true) then
		warn(locale.s("shell.nemo.call.no_microphone"), locale.s("shell.nemo.call.no_microphone_body"), set_up())
	else
		warn(locale.s("shell.nemo.call.couldnt_listen"), why)
	end
end

function M.hush()
	asked:set(nil)
	api.follow(nil, nil)
	api.speech("stop"):after(function() end, function() end)
end

local function voiceless()
	api.speech("status"):after(function(s: any)
		if s and not s.installed then
			ds.toast.show {
				key = "nemo-voice",
				title = locale.s("shell.nemo.call.no_voice"),
				body = locale.s("shell.nemo.call.no_voice_body"),
				action = if s.supported then set_up() else nil,
			}
		end
	end, function() end)
end

local function send(text: string)
	local message = store.new_id()
	asked:set({ message = message, heard = text })
	local function failed(err: any)
		local now = asked:peek()
		if now and now.message == message then
			asked:set(nil)
			api.follow(nil, nil)
		end
		local why = words_of(err)
		if string.find(why, "Claude Code or Codex", 1, true) then
			warn(locale.s("chat.nemo.no_brain_title"), locale.s("chat.nemo.no_brain_body"), {
				label = locale.s("chat.nemo.no_brain_action"),
				run = function()
					route.settings("providers")
				end,
			})
		else
			-- Nothing said is lost: it can be sent again by hand.
			warn(locale.s("shell.nemo.call.couldnt_send"), `“{text}”`)
		end
	end
	api.open(false):after(function(chat: any)
		api.follow(chat.chatId, message)
		local function try(left: number)
			store.send({ session = chat.chatId, text = text, message_id = message }):after(voiceless, function(err: any)
				if left > 0 and words_of(err) == "missing" then
					ui.after(AGAIN, function()
						try(left - 1)
					end)
				else
					failed(err)
				end
			end)
		end
		try(TRIES)
	end, failed)
end

function M.cancel()
	heard:set(nil)
	if mic:peek() then
		op("cancel")
	end
end
function M.send_now()
	local it = heard:peek()
	if it then
		heard:set(nil)
		send(it.text)
	end
end

function M.let_go()
	-- Let go before the microphone answered: this runs again once it has, and the first time counts.
	if held then
		tap = ui.now() - since < TAP
	end
	held = false
	combo_held:set(nil)
	if starting:peek() then
		-- The answer to the start sees that it was let go.
		return
	end
	if mic:peek() then
		op(if tap then "cancel" else "stop")
		if tap then
			ds.toast.show { key = "nemo-call", title = locale.s("shell.nemo.call.hold_hint") }
		end
	end
end

function M.hold(combo: string?)
	if held or starting:peek() or dictation.active:peek() then
		return
	end
	-- Speaking over Nemo, or again before the last words went, takes over from them.
	heard:set(nil)
	M.hush()
	held, since = true, ui.now()
	starting:set(true)
	combo_held:set(combo)
	local device = prefs.dictation_input:peek()
	api.listen({
		op = "start",
		device = if device == "system" then nil else device,
		model = prefs.dictation_model:peek(),
		hold = combo,
		target = TARGET,
	}):after(function(r: any)
		serial:set(r.serial)
		starting:set(false)
		if not held then
			M.let_go()
		end
	end, function(err: any)
		held = false
		starting:set(false)
		combo_held:set(nil)
		couldnt_listen(err)
	end)
end

ui.effect(function()
	local combo = combo_held:get()
	if combo and keys.let_go(combo) then
		M.let_go()
	end
end)
ui.effect(function()
	if ui.window.active:get() == false and held then
		M.let_go()
	end
end)

ui.effect(function()
	local s = dictation.state:get()
	local own = serial:get()
	if s.target ~= TARGET or own == nil or s.serial ~= own then
		return
	end
	if s.phase == "final" then
		serial:set(nil)
		op("cancel")
		local text = string.gsub(string.gsub(s.text or "", "^%s+", ""), "%s+$", "")
		if text == "" then
			ds.toast.show { key = "nemo-call", title = locale.s("shell.nemo.call.nothing_heard") }
			return
		end
		heard:set({ text = text })
	elseif s.phase == "failed" then
		serial:set(nil)
		couldnt_listen(s.error or "")
	elseif s.phase == "cancelled" then
		serial:set(nil)
	end
end)

-- The wait ends with what it waited for: a cancel, or a new press.
ui.effect(function()
	if heard:get() then
		ui.after(GRACE, M.send_now)
	end
end)

ui.effect(function()
	local it, reply = asked:get(), api.reply:get()
	if not it or not reply or reply.message ~= it.message then
		return
	end
	ui.after(0, function()
		if asked:peek() ~= it then
			return
		end
		api.speech("say", { reply = it.message, heard = it.heard, text = reply.text, done = reply.done }):after(function() end, function(err: any)
			warn(locale.s("shell.nemo.call.couldnt_speak"), words_of(err))
		end)
		if reply.done then
			asked:set(nil)
			api.follow(nil, nil)
		end
	end)
end)

ui.effect(function()
	local s = api.speaking:get()
	if s.phase == "failed" then
		warn(locale.s("shell.nemo.call.couldnt_speak"), s.error)
	end
end)

local was: api.Mood? = nil
ui.effect(function()
	local phase = M.phase:get()
	local mood: api.Mood? = nil
	if phase == "starting" or phase == "listening" then
		mood = "listening"
	elseif api.speaking:get().phase == "speaking" then
		mood = "speaking"
	elseif phase ~= nil or asked:get() then
		mood = "thinking"
	end
	if mood ~= was then
		was = mood
		api.call_mood:set(mood)
	end
end)

local command = keys.get(M.KEY) :: any
ui.command {
	id = command.id,
	title = keys.title(command),
	menu = command.menu,
	key = keys.key(command.id),
	run = function()
		M.hold(keys.combo(command.id))
	end,
}

-- On Nemo's card.
function M.Microphone(): Node
	local released = -1000
	return ds.Button {
		id = "nemo-microphone",
		label = ui.t("shell.nemo.call.hold"),
		tone = "ghost",
		shape = "pill",
		size = "sm",
		icon = true,
		on_press = function()
			M.hold(nil)
		end,
		on_release = function()
			released = ui.now()
			M.let_go()
		end,
		on_key = function(e: any): boolean
			if e.key == "Escape" and M.phase:peek() then
				held = false
				M.cancel()
				return true
			end
			if e.key == "Enter" or e.key == "Space" then
				if not e["repeat"] then
					M.hold(nil)
				end
				return true
			end
			return false
		end,
		on_key_up = function(e: any): boolean
			if e.key == "Enter" or e.key == "Space" then
				M.let_go()
				return true
			end
			return false
		end,
		-- A screen reader presses without holding: once to speak, once when done.
		on_click = function()
			if ui.now() - released < 100 then
				return
			end
			if held then
				M.let_go()
			else
				M.hold(nil)
			end
		end,
		ds.Icon { name = "microphone", size = 18 },
	}
end

-- Over any page while the person talks and until their words are sent.
function M.Host(): Node
	local wave = ui.computed(function(): string
		return M.phase:get() or "starting"
	end)
	local function is(phase: string): () -> boolean
		return function(): boolean
			return M.phase:get() == phase
		end
	end
	return ui.show(function(): boolean
		return M.phase:get() ~= nil
	end, function(): Node
		return ui.row {
			absolute = true,
			left = 0,
			right = 0,
			top = 52,
			justify = "center",
			px = "$space.4",
			pointer_events = "none",
			ui.row(glass.style({
				id = "nemo-heard",
				role = "status",
				live = "polite",
				pointer_events = "auto",
				w_full = true,
				max_w = 520,
				p = "$space.3",
				gap = "$space.3",
				items = "center",
				rounded = "$radius.xl",
				ui.column {
					grow = 1,
					min_w = 0,
					gap = "$space.2",
					ui.text {
						function(): string
							local phase = M.phase:get()
							if phase == "heard" then
								local it = heard:get()
								return if it then `“{it.text}”` else ""
							end
							return locale.s(if phase == "finalizing" then "shell.nemo.call.hearing" else "shell.nemo.call.listening")
						end,
						wrap = true,
						lines = 4,
						text_size = "$font.size.md",
						color = "$text.primary",
					},
					ui.show(is("listening"), ui.row { w_full = true, VoiceWave.VoiceWave { levels = dictation.levels, phase = wave } }),
				},
				ui.show(function(): boolean
					local phase = M.phase:get()
					return phase == "heard" or phase == "finalizing"
				end, ds.Button { ui.t("common.cancel"), id = "nemo-heard-cancel", tone = "secondary", size = "sm", on_click = M.cancel }),
				ui.show(is("heard"), ds.Button { ui.t("shell.nemo.call.send_now"), id = "nemo-heard-send", tone = "primary", size = "sm", on_click = M.send_now }),
			}, "menu")),
		}
	end)
end

return M
