-- What becomes of a finished task's work: a bar over its conversation to keep it (into the project's branch), have it changed, or discard it.

local ds = require("@ds")
local Rule = require("@ds/dots").Rule
local sessions = require("@account/sessions")
local task_changes = require("@account/task_changes")
local shared = require("@app/screens/chat/shared")
local prefs = require("@app/screens/settings/prefs")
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

function M.Bar(which: () -> string?): Node
	local function state(): State
		local id = which()
		return (id and M.by:get()[id]) or {}
	end
	-- Asked again each time the task ends a turn.
	local over = ui.computed(function(): string?
		local c = chat(which())
		if not c or (c.status ~= nil and not OVER[c.status]) then
			return nil
		end
		return `{c.id}\0{c.turn or ""}\0{c.status or ""}`
	end)
	ui.effect(function()
		local now = over:get()
		if now then
			M.refresh(string.match(now, "^[^%z]+") :: string)
		end
	end)
	local function shown(): boolean
		local work = state().work
		return over:get() ~= nil and work ~= nil and work.isolated and work.files > 0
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
	local function title(): string
		local m = state().met
		if m then
			return locale.s(`chat.outcome.{m.why}.title`, { branch = m.into or "" })
		end
		local c = chat(which())
		return locale.s(if c and c.status == "limited" then "chat.outcome.title_paused" else "chat.outcome.title")
	end
	local function detail(): string
		local s = state()
		local m = s.met
		if m then
			return if m.why == "failed" then m.message or "" else locale.s(`chat.outcome.{m.why}.body`, { files = listed(m.files) })
		end
		local work = s.work
		if not work then
			return ""
		end
		return if work.files == 1
			then locale.s("chat.outcome.one_file", { add = work.additions, del = work.deletions })
			else locale.s("chat.outcome.files", { n = work.files, add = work.additions, del = work.deletions })
	end
	return ui.show(shown, ui.row {
		id = "task-outcome",
		role = "group",
		label = ui.t("chat.outcome.label"),
		w_full = true,
		shrink = 0,
		px = "$space.5",
		pt = "$space.3",
		justify = "center",
		ui.column {
			w_full = true,
			max_w = function(): number
				return prefs.conversation_width:get()
			end,
			Rule(),
			ui.row {
				w_full = true,
				flex_wrap = true,
				gap = "$space.3",
				px = "$space.1",
				py = "$space.3",
				items = "center",
				ui.column {
					grow = 1,
					basis = 220,
					min_w = 0,
					live = "polite",
					gap = "$zeron.space.hair",
					ui.text { title, literal = true, wrap = true, text_size = "$font.size.md", weight = "$font.weight.medium", color = "$text.primary" },
					ui.text { detail, literal = true, wrap = true, text_size = "$font.size.sm", color = "$text.secondary" },
				},
				ui.row {
					shrink = 0,
					gap = "$space.2",
					items = "center",
					ui.show(function(): boolean
						return met() == "conflict"
					end, ds.Button {
						ui.t("chat.outcome.conflict.ask"),
						id = "task-merge",
						tone = "accent",
						size = "sm",
						on_click = function()
							local m = state().met
							if m then
								ask_to_merge(m)
							end
						end,
					}),
					ds.Button {
						function(): string
							return locale.s(if met() == "" then "chat.outcome.keep" else "chat.outcome.keep_again")
						end,
						id = "task-keep",
						tone = "primary",
						size = "sm",
						disabled = busy,
						on_click = act(M.keep),
					},
					ds.Button { ui.t("chat.outcome.change"), id = "task-change", tone = "secondary", size = "sm", disabled = busy, on_click = M.change },
					ds.Button {
						ui.t("chat.outcome.discard"),
						id = "task-discard",
						tone = "ghost",
						size = "sm",
						disabled = busy,
						on_click = act(function(id: string)
							discarding:set(id)
							discard_open:set(true)
						end),
					},
				},
			},
			Rule(),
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
