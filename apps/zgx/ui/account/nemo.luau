-- Nemo's conversation, and the agent it runs on and what they remember.

local M = {}

export type Brain = { harness: string, model: string?, reasoning: string? }
export type Brains = { chosen: Brain?, next: Brain? }

-- Something Nemo can't do without the person's word (zeron_proto::nemo::Approval).
export type Ask = { id: string, what: string, target: string, title: string, detail: string? }

-- Something put before the person (zeron_proto::nemo::Shown), numbered in the order it came to this window's app.
export type Shown = {
	n: number,
	what: "preview" | "file" | "changes" | "page",
	task: string?,
	title: string,
	url: string?,
	path: string?,
	line: number?,
	byNemo: boolean,
	finished: boolean,
}

-- What Nemo is doing: what a call says it is, else whether they are working on an answer.
export type Mood = "idle" | "listening" | "thinking" | "speaking"
M.busy = ui.shared("nemo.busy", false)
M.call_mood = ui.state("nemo_call_mood", nil :: Mood?)

function M.mood(): Mood
	return M.call_mood:get() or (if M.busy:get() then "thinking" else "idle")
end

-- What Nemo answers to the message followed, as it is written (src/nemo_reply.rs).
export type Reply = { message: string, text: string, done: boolean }
M.reply = ui.shared("nemo.reply", nil :: Reply?)
local CALL_LANE = "nemo-call"
-- nil follows nothing any more.
function M.follow(chat: string?, message: string?)
	ui.invoke("nemo.follow", { chat = chat, message = message })
	-- The conversation is kept up to date whatever page the person is on.
	ui.invoke("chat.open_lane", { slot = CALL_LANE, id = chat })
end

-- The microphone, which writes to the draft or, for a call, to Nemo (src/dictation.rs).
function M.listen(args: { [string]: any }): any
	return ui.call("dictation.call", args)
end

-- The call (src/call.rs). `heard` counts in `n`; `answer` is there when it was a plain yes or no.
export type Line = {
	phase: "off" | "starting" | "listening" | "hearing" | "finishing",
	muted: boolean,
	heard: { n: number, text: string, answer: boolean? }?,
	error: string?,
}
M.line = ui.shared("nemo.call", { phase = "off", muted = false } :: Line)
function M.on_call(): boolean
	return M.line:get().phase ~= "off"
end
function M.call(op: string, args: { [string]: any }?): any
	local asked = if args then table.clone(args) else {}
	asked.op = op
	return ui.call("call.call", asked)
end

-- Nemo's voice (src/speech.rs).
M.speaking = ui.shared("speech", { phase = "quiet" } :: { phase: "quiet" | "preparing" | "speaking" | "failed", error: string? })
M.voice_download = ui.shared("speech_download", { phase = "idle" } :: { phase: string, bytes: number?, total: number?, voice: string?, error: string? })
function M.speech(op: string, args: { [string]: any }?): any
	local asked = if args then table.clone(args) else {}
	asked.op = op
	return ui.call("speech.call", asked)
end

-- Whether Nemo's voice is on this computer.
M.voice_ready = ui.state("nemo_voice_ready", true)

-- What Nemo says by themselves during a call: what came of tasks, or of what the person allowed (src/nemo_reply.rs).
export type Report = { id: string, text: string }
M.reports = ui.shared("nemo.reports", {} :: { Report })
local REPORTS_LANE = "nemo-reports"
-- nil when the call is over.
function M.hear_reports(chat: string?)
	ui.invoke("nemo.hear_reports", { chat = chat })
	ui.invoke("chat.open_lane", { slot = REPORTS_LANE, id = chat })
end

-- What just happened to a task. During a call it waits here to be said aloud.
export type News = { id: string, title: string, kind: "done" | "input" | "failed" | "limited" }
M.news = ui.state("nemo_news", {} :: { News })
-- Of these tasks, those Nemo tells about themselves.
function M.tells(ids: { string }): any
	return ui.call("nemo.tells", ids)
end
function M.hear_of(news: { News })
	local ids = {}
	for _, it in news do
		table.insert(ids, it.id)
	end
	local function keep(told: { string }?)
		local all = table.clone(M.news:peek())
		for _, it in news do
			if not (told and table.find(told, it.id)) then
				table.insert(all, it)
			end
		end
		M.news:set(all)
	end
	M.tells(ids):after(keep, function()
		keep(nil)
	end)
end

M.shown = ui.shared("nemo.shown", {} :: { Shown })
M.asks = ui.shared("nemo.asks", {} :: { Ask })

function M.answer(id: string, allow: boolean): any
	return ui.call("nemo.answer", { id = id, allow = allow })
end

function M.open(fresh: boolean?): any
	return ui.call("nemo.open", fresh == true)
end

-- The person is about to speak: the agent Nemo runs on is started, for the answer not to wait for it.
function M.wake()
	ui.call("nemo.wake"):after(function() end, function() end)
end

function M.brain(): any
	return ui.call("nemo.brain")
end

-- nil leaves the choice to Helm.
function M.set_brain(brain: Brain?): any
	return ui.call("nemo.set_brain", brain)
end

-- A file of what Nemo remembers: a project's, or the person's preferences (zeron_engine::memory::Remembered).
export type Remembered = { project: string?, name: string, file: string, lines: number }

function M.memory(): any
	return ui.call("nemo.memory")
end

function M.open_memory(project: string?): any
	return ui.call("nemo.open_memory", project)
end

-- Gives what is left.
function M.delete_memory(project: string?): any
	return ui.call("nemo.delete_memory", project)
end

return M
