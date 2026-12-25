-- A task whose subscription ran out: a bar over its conversation to go on with another agent, wait for the quota to come back, or try again.

local ds = require("@ds")
local sessions = require("@account/sessions")
local prefs = require("@app/screens/settings/prefs")
local locale = require("@ds/locale")

local M = {}

export type Elsewhere = { harness: string, name: string, leftPercent: number? }
export type Paused = { harness: string, name: string, back_at: number?, waits_until: number?, elsewhere: { Elsewhere } }

M.by = ui.state("chat_task_pauses", {} :: { [string]: Paused })
local busy = ui.state("chat_task_pause_busy", false)

local MOST_AGENTS = 3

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

function M.refresh(id: string)
	sessions.paused_task(id):after(function(paused: any)
		M.by:set_key(id, paused)
	end, function() end)
end

function M.go_on(id: string, when: "now" | "later" | "never", harness: string?)
	if busy:peek() then
		return
	end
	busy:set(true)
	sessions.continue_task(id, when, harness):after(function(paused: any)
		busy:set(false)
		M.by:set_key(id, paused)
	end, function(err: any)
		busy:set(false)
		ds.toast.show {
			tone = "danger",
			title = locale.s("chat.quota.failed"),
			body = if type(err) == "table" and err.message then tostring(err.message) else tostring(err),
		}
		M.refresh(id)
	end)
end

-- The hour alone when it is within the day.
local function moment(at: number): string
	return if at - os.time() < 20 * 3600 then locale.clock(at) else `{locale.weekday(at)} {locale.clock(at)}`
end

function M.Bar(which: () -> string?): Node
	local limited = ui.computed(function(): string?
		local c = chat(which())
		return if c and c.status == "limited" then c.id else nil
	end)
	ui.effect(function()
		local id = limited:get()
		if id then
			M.refresh(id)
		end
	end)
	local function paused(): Paused?
		local id = limited:get()
		return if id then M.by:get()[id] else nil
	end
	local function waiting(): boolean
		local p = paused()
		return p ~= nil and p.waits_until ~= nil
	end
	local function act(when: "now" | "later" | "never", harness: string?): () -> ()
		return function()
			local id = limited:peek()
			if id then
				M.go_on(id, when, harness)
			end
		end
	end
	local function title(): string
		local p = paused()
		return if p then locale.s("chat.quota.title", { name = p.name }) else ""
	end
	local function detail(): string
		local p = paused()
		if not p then
			return ""
		elseif p.waits_until then
			return locale.s("chat.quota.waits", { at = moment(p.waits_until) })
		elseif p.back_at then
			return locale.s("chat.quota.back_at", { at = moment(p.back_at) })
		end
		return locale.s("chat.quota.back_unknown")
	end
	local agents = ui.computed(function(): { string }
		local out: { string } = {}
		local p = paused()
		for i, other in if p then p.elsewhere else {} do
			if i <= MOST_AGENTS then
				table.insert(out, other.harness)
			end
		end
		return out
	end)
	local function agent(harness: string): Node
		local function other(): Elsewhere?
			local p = paused()
			for _, e in if p then p.elsewhere else {} do
				if e.harness == harness then
					return e
				end
			end
			return nil
		end
		return ds.Button {
			function(): string
				local e = other()
				if not e then
					return ""
				end
				return if e.leftPercent
					then locale.s("chat.quota.elsewhere", { name = e.name, percent = e.leftPercent })
					else locale.s("chat.quota.elsewhere_unknown", { name = e.name })
			end,
			id = `quota-with-{harness}`,
			tone = "primary",
			size = "sm",
			disabled = function(): boolean
				return busy:get()
			end,
			on_click = act("now", harness),
		}
	end
	local function off(): boolean
		return busy:get()
	end
	return ui.show(function(): boolean
		return paused() ~= nil
	end, ui.row {
		id = "task-quota",
		role = "group",
		label = ui.t("chat.quota.label"),
		w_full = true,
		shrink = 0,
		px = "$space.5",
		pt = "$space.3",
		justify = "center",
		ui.row {
			w_full = true,
			max_w = function(): number
				return prefs.conversation_width:get() + 24
			end,
			flex_wrap = true,
			gap = "$space.3",
			px = "$space.4",
			py = "$space.3",
			items = "center",
			rounded = "$radius.xl",
			border = 1,
			border_color = "$border",
			bg = "$zeron.inset.bg",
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
				flex_wrap = true,
				gap = "$space.2",
				items = "center",
				ui.each(agents, agent, {
					key = function(harness: string): string
						return harness
					end,
				}),
				ui.show(function(): boolean
					local p = paused()
					return p ~= nil and p.back_at ~= nil and not waiting()
				end, ds.Button { ui.t("chat.quota.wait"), id = "quota-wait", tone = "secondary", size = "sm", disabled = off, on_click = act("later") }),
				ui.show(waiting, ds.Button { ui.t("chat.quota.no_wait"), id = "quota-no-wait", tone = "secondary", size = "sm", disabled = off, on_click = act("never") }),
				ds.Button { ui.t("chat.quota.again"), id = "quota-again", tone = "ghost", size = "sm", disabled = off, on_click = act("now") },
			},
		},
	})
end

return M
