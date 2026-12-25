-- What becomes of a finished task's work: under its last reply, what it changed, and the buttons to keep it (into the project's branch), have it changed, or discard it.

local ds = require("@ds")
local Rule = require("@ds/dots").Rule
local sessions = require("@account/sessions")
local task_changes = require("@account/task_changes")
local shared = require("@app/screens/chat/shared")
local boundary = require("@app/screens/shell/boundary")
local locale = require("@ds/locale")

local M = {}

type Work = { isolated: boolean, into: string?, files: number, additions: number, deletions: number }
-- What the last Keep met: the same lines changed on both sides, the person's own uncommitted work in the way, or an error.
type Met = { why: "conflict" | "blocked" | "failed", into: string?, files: { string }, message: string? }
export type State = { work: Work?, met: Met?, busy: boolean?, kept: string? }

M.by = ui.state("chat_task_outcomes", {} :: { [string]: State })
local discard_open = ui.state("chat_task_discard_open", false)
local discarding = ui.state("chat_task_discarding", nil :: string?)

local OVER = { done = true, failed = true, limited = true, woke = true }

local function chat(id: string?): sessions.Chat?
	if id then
		for _, c in sessions.now:get().chats do
			if c.id == id then
				return c
			end
		end
	end
	return nil
end

local function patch(id: string, change: { [string]: any })
	local now = table.clone(M.by:peek()[id] or {} :: State) :: any
	for k, v in change do
		now[k] = v
	end
	M.by:set_key(id, now)
end

local function words(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

function M.refresh(id: string)
	sessions.task_work(id):after(function(work: any)
		task_changes.took(id, work)
		local now = table.clone(M.by:peek()[id] or {} :: State)
		now.work = work
		M.by:set_key(id, now)
	end, function() end)
end

function M.keep(id: string)
	local now = table.clone(M.by:peek()[id] or {} :: State)
	if now.busy then
		return
	end
	now.busy, now.met = true, nil
	M.by:set_key(id, now)
	sessions.keep_task(id):after(function(result: any)
		if result.status == "kept" then
			M.by:set_key(id, { kept = result.into })
			task_changes.forget(id)
			ds.toast.show { title = locale.s("chat.outcome.kept", { branch = result.into }), tone = "success" }
		else
			patch(id, { busy = false, met = { why = result.status, into = result.into, files = result.files } })
		end
	end, function(err: any)
		patch(id, { busy = false, met = { why = "failed", files = {}, message = words(err) } })
	end)
end

function M.change()
	shared.focus:add(1)
end

function M.discard(id: string)
	patch(id, { busy = true })
	sessions.discard_task(id):after(function()
		task_changes.forget(id)
		M.by:set_key(id, nil)
		ds.toast.show { title = locale.s("chat.outcome.discarded") }
		local route = require("@app/screens/shell/route")
		if route.current:peek().session == id then
			route.new_chat()
		end
	end, function(err: any)
		patch(id, { busy = false, met = { why = "failed", files = {}, message = words(err) } })
	end)
end

-- Asks the task's own agent to bring the project's changes in, as a message the person can still read and change.
local function ask_to_merge(met: Met)
	local ask = locale.s("chat.outcome.merge_request", { branch = met.into or "", files = table.concat(met.files, ", ") })
	local typed = shared.text:peek()
	shared.text:set(if string.match(typed, "%S") then `{typed}\n{ask}` else ask)
	shared.focus:add(1)
end

local function listed(files: { string }): string
	local names: { string } = {}
	for i = 1, math.min(#files, 3) do
		table.insert(names, files[i])
	end
	local said = table.concat(names, ", ")
	return if #files > 3 then locale.s("chat.outcome.and_more", { files = said, n = #files - 3 }) else said
end

-- The task's last turn, once it is over: what it changed can be decided on.
local function over(id: string?): string?
	local c = chat(id)
	if not c or (c.status ~= nil and not OVER[c.status]) then
		return nil
	end
	return `{c.id}\0{c.turn or ""}\0{c.status or ""}`
end

-- Asks what the task changed, again each time it ends a turn.
function M.watch(which: () -> string?)
	local ended = ui.computed(function(): string?
		return over(which())
	end)
	ui.effect(function()
		local now = ended:get()
		if now then
			M.refresh(string.match(now, "^[^%z]+") :: string)
		end
	end)
end

function M.Bar(which: () -> string?): Node
	local function state(): State
		local id = which()
		return (id and M.by:get()[id]) or {}
	end
	local function shown(): boolean
		local work = state().work
		return over(which()) ~= nil and work ~= nil and work.isolated and work.files > 0
	end
	local function act(run: (id: string) -> ()): () -> ()
		return function()
			local id = which()
			if id then
				run(id)
			end
		end
	end
	local function busy(): boolean
		return state().busy == true
	end
	local function met(): string
		local m = state().met
		return if m then m.why else ""
	end
	local function paused(): boolean
		local c = chat(which())
		return c ~= nil and c.status == "limited"
	end
	-- What stands in the way, or that the task isn't finished.
	local function title(): string
		local m = state().met
		return if m then locale.s(`chat.outcome.{m.why}.title`, { branch = m.into or "" }) else locale.s("chat.outcome.title_paused")
	end
	local function detail(): string
		local m = state().met
		if not m then
			return ""
		end
		return if m.why == "failed" then m.message or "" else locale.s(`chat.outcome.{m.why}.body`, { files = listed(m.files) })
	end
	local function changed(): string
		local work = state().work
		local n = if work then work.files else 0
		return if n == 1 then locale.s("chat.outcome.one_file") else locale.s("chat.outcome.files", { n = n })
	end
	local function lines(sign: string, of: "additions" | "deletions", color: string): Node
		return ui.text {
			function(): string
				local work = state().work
				return if work then `{sign}{work[of]}` else ""
			end,
			literal = true,
			shrink = 0,
			tabular = true,
			font = "$font.mono",
			text_size = "$font.size.sm",
			color = color,
		}
	end
	return ui.show(shown, ui.column {
		id = "task-outcome",
		role = "group",
		label = ui.t("chat.outcome.label"),
		w_full = true,
		shrink = 0,
		gap = "$space.2",
		Rule(),
		ui.row {
			w_full = true,
			gap = "$space.2",
			items = "center",
			ui.text {
				changed,
				id = "task-files",
				literal = true,
				shrink = 0,
				text_size = "$zeron.list.text",
				weight = "$font.weight.semibold",
				color = "$text.primary",
				tooltip = ds.Tooltip { ui.t("chat.outcome.apart") },
			},
			lines("+", "additions", "$text.primary"),
			lines("−", "deletions", "$text.tertiary"),
			ui.div { grow = 1 },
			ds.Button {
				ui.t("chat.outcome.see"),
				id = "task-see",
				tone = "ghost",
				size = "sm",
				mr = ui.raw(-8, "its words end where the line does"),
				on_click = function()
					local panel: any = boundary.load("@app/screens/panel")
					if panel and panel.show_place then
						panel.show_place("changes")
					end
				end,
			},
		},
		Rule(),
		ui.show(function(): boolean
			return state().met ~= nil or paused()
		end, ui.column {
			w_full = true,
			live = "polite",
			pt = "$space.1",
			gap = "$zeron.space.hair",
			ui.text { title, literal = true, wrap = true, text_size = "$zeron.list.text", weight = "$font.weight.medium", color = "$text.primary" },
			ui.show(function(): boolean
				return detail() ~= ""
			end, ui.text { detail, literal = true, wrap = true, text_size = "$font.size.md", color = "$text.secondary" }),
		}),
		ui.row {
			w_full = true,
			flex_wrap = true,
			pt = "$space.1",
			gap = "$space.2",
			items = "center",
			ui.show(function(): boolean
				return met() == "conflict"
			end, ds.Button {
				ui.t("chat.outcome.conflict.ask"),
				id = "task-merge",
				tone = "primary",
				on_click = function()
					local m = state().met
					if m then
						ask_to_merge(m)
					end
				end,
			}),
			ui.show(function(): boolean
				return met() == "conflict"
			end, ds.Button {
				ui.t("chat.outcome.keep_again"),
				id = "task-keep",
				tone = "secondary",
				disabled = busy,
				on_click = act(M.keep),
			}, ds.Button {
				function(): string
					return locale.s(if met() == "" then "chat.outcome.keep" else "chat.outcome.keep_again")
				end,
				id = "task-keep",
				tone = "primary",
				disabled = busy,
				on_click = act(M.keep),
			}),
			ds.Button { ui.t("chat.outcome.change"), id = "task-change", tone = "secondary", disabled = busy, on_click = M.change },
			ds.Button {
				ui.t("chat.outcome.discard"),
				id = "task-discard",
				tone = "secondary",
				disabled = busy,
				on_click = act(function(id: string)
					discarding:set(id)
					discard_open:set(true)
				end),
			},
		},
	})
end

function M.Question(): Node
	return ds.Dialog {
		open = discard_open,
		title = ui.t("chat.outcome.discard_title") :: any,
		tone = "danger",
		size = "sm",
		confirm = {
			label = ui.t("chat.outcome.discard") :: any,
			on_click = function()
				local id = discarding:peek()
				discarding:set(nil)
				if id then
					M.discard(id)
				end
			end,
		},
		ui.text { ui.t("chat.outcome.discard_body"), wrap = true, text_size = "$font.size.md", color = "$text.secondary" },
	}
end

return M
