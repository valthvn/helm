-- Nemo's own conversation: opening it, the page before the first message, and the bar under its composer (Nemo's brain, and starting over).

local ds = require("@ds")
local Rule = require("@ds/dots").Rule
local locale = require("@ds/locale")
local api = require("@account/nemo")
local route = require("@app/screens/shell/route")
local store = require("@app/screens/chat/store")
local prefs = require("@app/screens/settings/prefs")
local Memory = require("@app/screens/chat/memory")
local first_call = require("@app/screens/shell/first_call")

local M = {}

-- The agents that can be Nemo's brain, as in the engine (zeron_proto::nemo::can_be_brain).
local BRAINS = { ["claude-code"] = true, codex = true }
local NAMES = { ["claude-code"] = "Claude Code", codex = "Codex" }
local AUTO = "auto"

M.brains = ui.state("nemo_brains", {} :: api.Brains)
local current = ui.state("nemo_chat", nil :: string?)
local busy = ui.state("nemo_opening", false)

local function said(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

local function failed(err: any)
	local words = said(err)
	if string.find(words, "Claude Code or Codex", 1, true) then
		ds.toast.show {
			key = "nemo",
			tone = "warning",
			title = locale.s("chat.nemo.no_brain_title"),
			body = locale.s("chat.nemo.no_brain_body"),
			action = {
				label = locale.s("chat.nemo.no_brain_action"),
				run = function()
					route.settings("providers")
				end,
			},
		}
		return
	end
	ds.toast.show { key = "nemo", tone = "danger", title = locale.s("chat.nemo.failed"), body = words }
end

function M.refresh()
	api.brain():after(function(brains: api.Brains?)
		M.brains:set(brains or {})
	end, function() end)
end

local function opened(fresh: boolean)
	if busy:peek() then
		return
	end
	busy:set(true)
	local from = route.chat:peek().session
	api.open(fresh):after(function(chat: any)
		busy:set(false)
		current:set(chat.chatId)
		M.refresh()
		-- The person may have gone elsewhere since.
		if route.chat:peek().session == from then
			route.open_session(chat.chatId)
		end
	end, function(err: any)
		busy:set(false)
		failed(err)
	end)
end

function M.open()
	local known = current:peek()
	if known then
		route.open_session(known)
	end
	opened(false)
end

function M.start_over()
	opened(true)
end

local function started(): boolean
	return store.messages:len() > 0
end

function M.choose(value: string)
	local brain: api.Brain? = nil
	if value ~= AUTO then
		local harness, model = string.match(value, "^([^/]+)/(.*)$")
		if not harness then
			return
		end
		local low = false
		for _, m in store.catalog:peek().models :: { any } do
			if m.value == value then
				for _, e in m.efforts or {} do
					low = low or e.value == "low"
				end
			end
		end
		brain = { harness = harness, model = model, reasoning = if low then "low" else nil }
	end
	api.set_brain(brain):after(function(brains: api.Brains?)
		M.brains:set(brains or {})
		if started() then
			ds.toast.show {
				key = "nemo",
				title = locale.s("chat.nemo.brain_next"),
				action = { label = locale.s("chat.nemo.fresh"), run = M.start_over },
			}
		else
			-- Nothing said yet: this conversation takes the new brain.
			opened(false)
		end
	end, failed)
end

local function value_of(brain: api.Brain?): string?
	return if brain then `{brain.harness}/{brain.model or ""}` else nil
end

local function name_of(brain: api.Brain?): string
	if not brain then
		return ""
	end
	local value = value_of(brain)
	for _, m in store.catalog:get().models :: { any } do
		if m.value == value then
			return m.label
		end
	end
	return brain.model or NAMES[brain.harness] or brain.harness
end

local function items(): { any }
	local next = M.brains:get().next
	local out: { any } = {
		{
			value = AUTO,
			label = locale.s("chat.nemo.auto"),
			icon = "magic-stick",
			description = locale.s("chat.nemo.auto_hint"),
		},
	}
	local marks: { [string]: any } = {}
	for _, h in store.catalog:get().harnesses :: { any } do
		marks[h.id] = h.mark
	end
	for _, m in store.catalog:get().models :: { any } do
		if BRAINS[m.harness] then
			table.insert(out, { value = m.value, label = m.label, mark = marks[m.harness], hint = NAMES[m.harness] })
		end
	end
	local chosen = value_of(M.brains:get().chosen)
	if chosen and next then
		local listed = false
		for _, item in out do
			listed = listed or item.value == chosen
		end
		if not listed then
			table.insert(out, { value = chosen, label = name_of(next) })
		end
	end
	return out
end

-- What this conversation runs on, not what the next one will.
local function running_on(): string
	local s = store.session:get()
	if started() and s and route.is_nemo(s.id) then
		return s.model_label or NAMES[s.harness or ""] or ""
	end
	return name_of(M.brains:get().next)
end

function M.Bar(shown: () -> boolean): Node
	local value = ui.state("nemo_brain_value", AUTO :: string?)
	ui.effect(function()
		value:set(value_of(M.brains:get().chosen) or AUTO)
	end)
	ui.effect(function()
		if shown() then
			M.refresh()
		end
	end)
	return ui.row {
		id = "nemo-bar",
		w_full = true,
		items = "center",
		justify = "between",
		gap = "$space.2",
		ds.Dropdown {
			value = value,
			items = items,
			label = ui.t("chat.nemo.brain") :: any,
			width = 280,
			on_open = M.refresh,
			on_choose = M.choose,
			head = ui.div {
				px = "$space.3",
				py = "$space.2",
				ui.text { ui.t("chat.nemo.brain_hint"), text_size = "$font.size.xs", color = "$text.tertiary" },
			},
			trigger = function(menu: any): Node
				return ds.Button {
					function(): string
						local name = running_on()
						return if name == "" then locale.s("chat.nemo.brain") else locale.s("chat.nemo.brain_on", { model = name })
					end,
					id = "nemo-brain",
					tone = "ghost",
					size = "sm",
					on_click = menu.toggle,
				}
			end,
		},
		ui.row {
			shrink = 0,
			gap = "$space.1",
			ds.Button {
				ui.t("chat.nemo.memory.button"),
				id = "nemo-memory-open",
				tone = "ghost",
				size = "sm",
				on_click = Memory.show,
			},
			ui.show(started, ds.Button {
				ui.t("chat.nemo.fresh"),
				id = "nemo-fresh",
				tone = "ghost",
				size = "sm",
				on_click = M.start_over,
			}),
		},
		Memory.Dialog(),
	}
end

local answering = ui.state("nemo_answering", {} :: { [string]: boolean })

function M.answer(ask: api.Ask, allow: boolean)
	if answering:peek()[ask.id] then
		return
	end
	answering:set_key(ask.id, true)
	api.answer(ask.id, allow):after(function(said: any)
		answering:set_key(ask.id, nil)
		local result = if type(said) == "table" then said.result else nil
		-- Keep met the project's own changes: nothing was merged.
		if allow and ask.what == "keep" and type(result) == "table" and result.status ~= "kept" then
			local files = table.concat(result.files or {}, ", ")
			ds.toast.show {
				tone = "warning",
				title = locale.s(`chat.outcome.{result.status}.title`, { branch = result.into or "" }),
				body = locale.s(`chat.outcome.{result.status}.body`, { files = files }),
			}
		end
	end, function(err: any)
		answering:set_key(ask.id, nil)
		ds.toast.show { tone = "danger", title = locale.s("chat.nemo.ask.failed"), body = said(err) }
	end)
end

local function ask_row(ask: api.Ask): Node
	local function busy(): boolean
		return answering:get()[ask.id] == true
	end
	return ui.row {
		id = `nemo-ask-{ask.what}`,
		role = "group",
		w_full = true,
		flex_wrap = true,
		gap = "$space.3",
		px = "$space.1",
		py = "$space.2",
		items = "center",
		ui.column {
			grow = 1,
			basis = 220,
			min_w = 0,
			gap = "$zeron.space.hair",
			ui.text {
				function(): string
					return locale.s(`chat.nemo.ask.{ask.what}`, { title = ask.title })
				end,
				literal = true,
				wrap = true,
				text_size = "$font.size.md",
				weight = "$font.weight.medium",
				color = "$text.primary",
			},
			if ask.detail and ask.detail ~= ""
				then ui.text { ask.detail, literal = true, wrap = true, lines = 3, text_size = "$font.size.sm", color = "$text.secondary" }
				else nil,
		},
		ui.row {
			shrink = 0,
			gap = "$space.2",
			items = "center",
			ds.Button {
				ui.t("chat.nemo.ask.refuse"),
				tone = "ghost",
				size = "sm",
				disabled = busy,
				on_click = function()
					M.answer(ask, false)
				end,
			},
			ds.Button {
				ui.t("chat.nemo.ask.allow"),
				tone = if ask.what == "discard" then "danger" else "primary",
				size = "sm",
				disabled = busy,
				on_click = function()
					M.answer(ask, true)
				end,
			},
		},
	}
end

-- What Nemo waits for the person to allow, over their conversation.
function M.Asks(which: () -> string?): Node
	local ids = ui.computed(function(): { string }
		local out: { string } = {}
		for _, ask in api.asks:get() do
			table.insert(out, ask.id)
		end
		return out
	end)
	return ui.show(function(): boolean
		return route.is_nemo(which()) and #api.asks:get() > 0
	end, ui.column {
		id = "nemo-asks",
		role = "group",
		label = ui.t("chat.nemo.ask.label"),
		live = "polite",
		w_full = true,
		shrink = 0,
		items = "center",
		px = "$space.5",
		pt = "$space.3",
		ui.column {
			w_full = true,
			max_w = function(): number
				return prefs.conversation_width:get() + 24
			end,
			Rule(),
			ui.each(ids, function(id: string): Node
				for _, ask in api.asks:peek() do
					if ask.id == id then
						return ui.column { w_full = true, ask_row(ask), Rule() }
					end
				end
				return ui.div {}
			end),
		},
	})
end

local LARGEST, SMALLEST = 200, 96

-- Before the first message: the captain, and what to ask of them.
function M.Welcome(): Node
	local Portrait = require("@app/screens/shell/nemo").Portrait
	local room = ui.use_state(0)
	local function side(): number
		local s = math.min(room:get() * 0.4, LARGEST)
		return if s >= SMALLEST then math.floor(s) else 0
	end
	return ui.column {
		id = "nemo-welcome",
		w_full = true,
		h_full = true,
		min_h = 0,
		items = "center",
		justify = "center",
		px = "$space.5",
		gap = "$space.4",
		overflow = "hidden",
		on_resize = function(size: { w: number, h: number })
			if math.abs(room:peek() - size.h) >= 0.5 then
				room:set(size.h)
			end
		end,
		ui.show(function(): boolean
			-- Already at the top of the left column when it is open.
			return side() > 0 and require("@app/screens/shell/view").collapsed:get()
		end, Portrait { id = "nemo-portrait", size = side }),
		ui.column {
			items = "center",
			gap = "$space.2",
			max_w = 440,
			ui.text { ui.t("chat.nemo.hello"), text_size = "$font.size.lg", weight = "$font.weight.semibold", color = "$text.primary", align = "center" },
			ui.text { ui.t("chat.nemo.what"), text_size = "$font.size.sm", color = "$text.secondary", align = "center" },
		},
		ui.show(first_call.coming, ui.text {
			function(): string
				return ui.t("shell.nemo.first_call.coming", { percent = math.floor(first_call.part() * 100) }):get()
			end,
			id = "nemo-voice-coming",
			text_size = "$font.size.sm",
			color = "$text.tertiary",
			align = "center",
		}),
		ui.show(function(): boolean
			return not api.on_call() and not first_call.coming()
		end, function(): Node
			local call = require("@app/screens/shell/call")
			return ui.row {
				gap = "$space.2",
				items = "center",
				ds.Button {
					ds.Icon { name = "phone", size = 16 },
					ui.t("shell.nemo.call.start"),
					id = "nemo-welcome-call",
					tone = "primary",
					on_click = call.start,
				},
				call.Microphone(),
			}
		end),
	}
end

function M.empty(id: string?): boolean
	return id ~= nil and route.is_nemo(id) and not started() and store.draft:get().text == ""
end

return M
