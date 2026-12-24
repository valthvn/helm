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
local first_call = require("@app/screens/shell/first_call")

local M = {}

M.KEY = "shell.talk_to_nemo"
local TARGET = "nemo"
-- Held for less is a press by mistake.
local TAP = 300
-- How long what was heard can be cancelled before it goes.
local GRACE = 2500
-- In a call the talk has to flow: words go at once, unless more are being said, and can be taken back until Nemo answers.
local CALL_GRACE = 0
-- Past this without a word from Nemo, a few say that the person was heard.
local SILENCE = 1600
-- What Nemo waits for is asked aloud, and once more if the talk went elsewhere.
local TIMES = 2
-- What happened to tasks is told once nobody has spoken for this long, and longer when a question waits for its answer.
local PAUSE, ANSWER_PAUSE = 1200, 8000
-- A conversation just opened isn't in the app's list at once.
local TRIES, AGAIN = 10, 300

type Heard = { text: string }
type Asked = { message: string, heard: string, chat: string?, call: boolean }

local heard = ui.state("nemo_heard", nil :: Heard?)
local asked = ui.state("nemo_asked", nil :: Asked?)
local combo_held = ui.state("nemo_combo_held", nil :: string?)
-- Set from the press until the microphone's own state tells.
local starting = ui.state("nemo_call_starting", false)
local calling = ui.state("nemo_calling", false)
-- What Nemo just asked aloud, and nothing was said since: the only thing a spoken yes can allow.
local asking = ui.state("nemo_asking", nil :: string?)
-- What was being asked when the person began to speak.
local answering: string? = nil
-- The question that was begun aloud: a yes from before it answers something else.
local put: string? = nil
local told: { [string]: number } = {}
local voice_ready = api.voice_ready
local telling = ui.state("nemo_telling", false)
local reported = ui.state("nemo_reported", {} :: { [string]: boolean })
local since, held, tap = 0, false, false
-- The capture this waits for; its end can come before the answer to its start.
local serial = ui.state("nemo_call_serial", nil :: number?)

-- What the answer needs is started while the person speaks.
local function get_ready()
	api.wake()
	api.speech("warm"):after(function() end, function() end)
end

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
-- Sent from the call, and Nemo hasn't begun to answer.
local sent = ui.computed(function(): boolean
	local it, reply = asked:get(), api.reply:get()
	return it ~= nil and it.call and not (reply and reply.message == it.message and reply.text ~= "")
end)
M.phase = ui.computed(function(): string?
	return mic:get() or (if heard:get() then "heard" elseif sent:get() then "sent" else nil)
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
	elseif why == "busy" then
		warn(locale.s("shell.nemo.call.busy"), locale.s("shell.nemo.call.busy_body"))
	elseif string.find(why, "No microphone", 1, true) then
		warn(locale.s("shell.nemo.call.no_microphone"), locale.s("shell.nemo.call.no_microphone_body"), set_up())
	else
		warn(locale.s("shell.nemo.call.couldnt_listen"), why)
	end
end

local function unfollow()
	asked:set(nil)
	api.follow(nil, nil)
end
function M.hush()
	unfollow()
	api.speech("stop"):after(function() end, function() end)
end

local function voiceless()
	api.speech("status"):after(function(s: any)
		voice_ready:set(s ~= nil and s.installed == true)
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

-- Cancelled before Nemo's conversation was open.
local dropped: { [string]: boolean } = {}

local function send(text: string)
	local message = store.new_id()
	asked:set({ message = message, heard = text, call = api.on_call() })
	local function ours(): boolean
		local now = asked:peek()
		return now ~= nil and now.message == message
	end
	local function failed(err: any)
		if ours() then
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
		if dropped[message] then
			dropped[message] = nil
			return
		end
		if ours() then
			local now: any = table.clone(asked:peek() :: any)
			now.chat = chat.chatId
			asked:set(now)
		end
		api.follow(chat.chatId, message)
		if api.on_call() then
			api.hear_reports(chat.chatId)
		end
		local function try(left: number)
			store.send({ session = chat.chatId, text = text, message_id = message, now = true }):after(voiceless, function(err: any)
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
	local it = asked:peek()
	if not heard:peek() and it and sent:peek() then
		if it.chat then
			store.interrupt(it.chat)
		else
			dropped[it.message] = true
		end
		M.hush()
	end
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

M.on = ui.computed(function(): boolean
	return calling:get() or api.on_call()
end)

function M.start()
	if M.on:peek() then
		return
	end
	if mic:peek() then
		op("cancel")
	end
	told, answering, put = {}, nil, nil
	asking:set(nil)
	telling:set(false)
	reported:set({})
	api.news:set({})
	calling:set(true)
	get_ready()
	local device = prefs.dictation_input:peek()
	api.call("start", { device = if device == "system" then nil else device, model = prefs.dictation_model:peek() }):after(function()
		calling:set(false)
		voiceless()
		first_call.answered()
		api.open(false):after(function(chat: any)
			if api.on_call() then
				api.hear_reports(chat.chatId)
			end
		end, function() end)
	end, function(err: any)
		calling:set(false)
		couldnt_listen(err)
	end)
end
-- What Nemo and the tasks are doing goes on.
function M.hang_up()
	heard:set(nil)
	asking:set(nil)
	unfollow()
	api.call("hang_up"):after(function() end, function() end)
end
-- After a click on a notification.
function M.offer()
	if not M.on:peek() then
		ds.toast.show {
			key = "nemo-call",
			title = locale.s("shell.nemo.call.offer"),
			action = { label = locale.s("shell.nemo.call.start"), run = M.start },
		}
	end
end
function M.mute(on: boolean)
	api.call("mute", { on = on }):after(function() end, function() end)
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
	if held or starting:peek() or dictation.active:peek() or M.on:peek() then
		return
	end
	-- Speaking over Nemo, or again before the last words went, takes over from them.
	heard:set(nil)
	M.hush()
	held, since = true, ui.now()
	get_ready()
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
	if not heard:get() then
		return
	end
	local phase = api.line:get().phase
	if phase == "off" then
		ui.after(GRACE, M.send_now)
	elseif phase ~= "hearing" and phase ~= "finishing" then
		ui.after(CALL_GRACE, M.send_now)
	end
end)

local function waits_for(id: string?): any?
	for _, ask in api.asks:peek() do
		if ask.id == id then
			return ask
		end
	end
	return nil
end

local last_n, last_phase = 0, "off"
ui.effect(function()
	local line = api.line:get()
	local before = last_phase
	last_phase = line.phase
	if line.phase == "hearing" and before ~= "hearing" then
		local id = asking:peek()
		answering = if id == put then id else nil
		get_ready()
	end
	if line.phase == "off" and before ~= "off" then
		heard:set(nil)
		asking:set(nil)
		api.hear_reports(nil)
		if line.error then
			unfollow()
			couldnt_listen(line.error)
		end
	end
	local it = line.heard
	if not it then
		last_n = 0
		return
	elseif it.n == last_n then
		return
	end
	last_n = it.n
	-- They spoke over Nemo, or after them: what was being said is over.
	unfollow()
	local ask = waits_for(answering)
	answering = nil
	asking:set(nil)
	if ask and it.answer ~= nil and not heard:peek() then
		require("@app/screens/chat/nemo").answer(ask, it.answer)
		return
	end
	local had = heard:peek()
	heard:set({ text = if had then `{had.text} {it.text}` else it.text })
end)

-- What happened to tasks, or what Nemo says of it, never over the person nor over Nemo.
ui.effect(function()
	local line, speaking = api.line:get(), api.speaking:get().phase
	local news, report = api.news:get(), nil :: api.Report?
	for _, it in api.reports:get() do
		if not reported:get()[it.id] then
			report = it
			break
		end
	end
	if line.phase ~= "listening" or not voice_ready:get() or telling:get() then
		return
	elseif speaking == "speaking" or speaking == "preparing" or heard:get() or asked:get() then
		return
	elseif #news == 0 and (not report or api.busy:get()) then
		return
	end
	ui.after(if asking:get() then ANSWER_PAUSE else PAUSE, function()
		local id = asking:peek()
		if id then
			-- A yes said after this could be about it: the question is asked again.
			told[id] = math.max(0, (told[id] or 1) - 1)
			put = nil
			asking:set(nil)
		end
		telling:set(true)
		local last = if line.heard then line.heard.text else ""
		local saying
		if #news > 0 then
			api.news:set({})
			saying = api.speech("tell", { tasks = news, heard = last })
		else
			local it = report :: api.Report
			local all = table.clone(reported:peek())
			all[it.id] = true
			reported:set(all)
			saying = api.speech("say", { reply = it.id, heard = last, text = it.text, done = true })
		end
		saying:after(function()
			telling:set(false)
		end, function()
			telling:set(false)
		end)
	end)
end)

-- One question at a time, once Nemo and the person are done talking.
ui.effect(function()
	local line, speaking = api.line:get(), api.speaking:get().phase
	local asks = api.asks:get()
	if line.phase ~= "listening" or line.muted or not voice_ready:get() or telling:get() then
		return
	end
	if speaking == "speaking" or speaking == "preparing" or heard:get() or asked:get() or asking:get() then
		return
	end
	for _, ask in asks do
		local times = told[ask.id] or 0
		if times < TIMES then
			ui.after(0, function()
				told[ask.id] = times + 1
				put = nil
				asking:set(ask.id)
				api.speech("ask", { id = ask.id, what = ask.what, title = ask.title, heard = if line.heard then line.heard.text else "" }):after(function() end, function()
					asking:set(nil)
				end)
			end)
			return
		end
	end
end)
ui.effect(function()
	if api.speaking:get().phase == "speaking" then
		put = asking:peek()
	end
end)
-- Allowed or refused with a button meanwhile.
ui.effect(function()
	api.asks:get()
	local id = asking:peek()
	if id and not waits_for(id) then
		asking:set(nil)
		api.speech("stop"):after(function() end, function() end)
	end
end)

ui.effect(function()
	local it = asked:get()
	if it and voice_ready:get() then
		ui.after(SILENCE, function()
			api.speech("wait", { reply = it.message, heard = it.heard }):after(function() end, function() end)
		end)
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
		if not voice_ready:peek() then
			if reply.done then
				unfollow()
			end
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
	local line = api.line:get()
	if phase == "starting" or phase == "listening" or line.phase == "hearing" then
		mood = "listening"
	elseif api.speaking:get().phase == "speaking" then
		mood = "speaking"
	elseif phase ~= nil or asked:get() or line.phase == "finishing" then
		mood = "thinking"
	elseif line.phase ~= "off" and not line.muted and not api.busy:get() then
		mood = "listening"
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

for id, run in
	{
		["shell.call_nemo"] = function()
			if M.on:peek() then
				M.hang_up()
			else
				M.start()
			end
		end,
		["shell.mute_nemo"] = function()
			if api.line:peek().phase ~= "off" then
				M.mute(not api.line:peek().muted)
			end
		end,
	}
do
	local k = keys.get(id) :: any
	ui.command { id = id, title = keys.title(k), menu = k.menu, key = keys.key(id), run = run }
end

local function MuteAndHangUp(where: string): Node
	return ui.row {
		shrink = 0,
		gap = "$space.1",
		ds.Button {
			id = `{where}-mute`,
			label = function(): string
				return locale.s(if api.line:get().muted then "shell.nemo.call.unmute" else "shell.nemo.call.mute")
			end,
			pressed = function(): boolean
				return api.line:get().muted
			end,
			tone = "ghost",
			shape = "pill",
			size = "sm",
			icon = true,
			on_click = function()
				M.mute(not api.line:peek().muted)
			end,
			ds.Icon {
				name = function(): any
					return if api.line:get().muted then "microphone-off" else "microphone"
				end,
				size = 18,
			},
		},
		ds.Button {
			id = `{where}-hang-up`,
			label = ui.t("shell.nemo.call.hang_up"),
			tone = "danger",
			shape = "pill",
			size = "sm",
			icon = true,
			on_click = M.hang_up,
			ds.Icon { name = "end-call", size = 18 },
		},
	}
end

-- On Nemo's card: calling, or what a call needs at hand whatever is on the screen.
function M.Buttons(): Node
	return ui.show(M.on, function(): Node
		return MuteAndHangUp("nemo")
	end, function(): Node
		return ui.row {
			shrink = 0,
			gap = "$space.1",
			M.Microphone(),
			ds.Button {
				id = "nemo-call",
				label = ui.t("shell.nemo.call.start"),
				tone = "ghost",
				shape = "pill",
				size = "sm",
				icon = true,
				on_click = function()
					require("@app/screens/chat/nemo").open()
					M.start()
				end,
				ds.Icon { name = "phone", size = 18 },
			},
		}
	end)
end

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

-- Mute and hang up where Nemo's card isn't.
local function Bar(): Node
	return ui.row(glass.style({
		id = "nemo-call-bar",
		role = "group",
		label = ui.t("shell.nemo.call.bar"),
		pointer_events = "auto",
		p = "$space.1",
		pl = "$space.3",
		gap = "$space.3",
		items = "center",
		rounded = "$radius.full",
		ui.text {
			function(): string
				local mood = api.mood()
				local muted = api.line:get().muted and mood ~= "speaking" and mood ~= "thinking"
				return `Nemo · {locale.s(if muted then "shell.nemo.muted" elseif mood == "idle" then "shell.nemo.listening" else `shell.nemo.{mood}`)}`
			end,
			text_size = "$font.size.sm",
			color = "$text.primary",
		},
		MuteAndHangUp("nemo-bar"),
	}, "menu"))
end

-- Over any page while the person talks and until their words are sent.
function M.Host(no_card: () -> boolean): Node
	local wave = ui.computed(function(): string
		return M.phase:get() or "starting"
	end)
	local function is(phase: string): () -> boolean
		return function(): boolean
			return M.phase:get() == phase
		end
	end
	local function bar(): boolean
		return M.on:get() and no_card()
	end
	return ui.show(function(): boolean
		return M.phase:get() ~= nil or bar()
	end, function(): Node
		return ui.column {
			absolute = true,
			left = 0,
			right = 0,
			-- In settings the bar fits beside the window's buttons, off the page's title.
			top = function(): number
				return if route.current:get().name == "settings" then 4 else 52
			end,
			items = "center",
			gap = "$space.2",
			px = "$space.4",
			pointer_events = "none",
			ui.show(bar, Bar),
			ui.show(function(): boolean
				return M.phase:get() ~= nil
			end, function(): Node return ui.row(glass.style({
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
							if phase == "heard" or phase == "sent" then
								local it, now = heard:get(), asked:get()
								return if it then `“{it.text}”` elseif now then `“{now.heard}”` else ""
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
					return phase == "heard" or phase == "sent" or phase == "finalizing"
				end, ds.Button { ui.t("common.cancel"), id = "nemo-heard-cancel", tone = "secondary", size = "sm", on_click = M.cancel }),
				ui.show(function(): boolean
					return M.phase:get() == "heard" and not api.on_call()
				end, ds.Button { ui.t("shell.nemo.call.send_now"), id = "nemo-heard-send", tone = "primary", size = "sm", on_click = M.send_now }),
			}, "menu")) end),
		}
	end)
end

return M
