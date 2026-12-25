-- What is left of each subscription, a line each at the foot of the left column, by the window that will run out first.

local agents = require("@account/agents")
local control = require("@ds/control")
local locale = require("@ds/locale")
local PrivateText = require("@ds/private_text")
local SessionRow = require("@ds/session_row")
local Tooltip = require("@ds/tooltip")
local route = require("@app/screens/shell/route")

local M = {}

type Quota = { id: string, name: string, left: number, windows: { { label: string, used: number } } }

-- Claude Code and Codex first: the two agents Helm supports.
local FIRST = { ["claude-code"] = 1, codex = 2 }

local function quotas(): { Quota }
	local by = agents.on_device:get()[""] or {}
	local harnesses: { string } = {}
	for harness in by do
		table.insert(harnesses, harness)
	end
	table.sort(harnesses, function(a, b)
		local x, y = FIRST[a] or 3, FIRST[b] or 3
		return if x ~= y then x < y else a < b
	end)
	local out: { Quota } = {}
	for _, harness in harnesses do
		local measured: { any } = {}
		for _, account in by[harness] do
			if #(account.windows or {}) > 0 then
				table.insert(measured, account)
			end
		end
		for i, account in measured do
			local used = 0
			for _, w in account.windows do
				used = math.max(used, w.used)
			end
			local name = SessionRow.agent_name(harness) or harness
			if #measured > 1 then
				local email = account.email or ""
				name = if PrivateText.hidden:get() or email == "" then `{name} {i}` else `{name} · {email}`
			end
			table.insert(out, { id = `{harness}/{account.id}`, name = name, left = 1 - used, windows = account.windows })
		end
	end
	return out
end

local function percent(v: number): number
	return math.floor(v * 100 + 0.5)
end

local DOTS, LINE = 12, 20

local function gauge(left: () -> number): Node
	local dots: { [any]: any } = { shrink = 0, gap = "$space.1", items = "center", aria_hidden = true }
	for i = 1, DOTS do
		table.insert(dots, ui.div {
			w = 5,
			h = 5,
			shrink = 0,
			rounded = "$radius.full",
			bg = "$text.primary",
			opacity = function(): number
				return if i <= math.floor(left() * DOTS + 0.5) then 1 else 0.24
			end,
		})
	end
	return ui.row(dots)
end

local function row(id: string, list: () -> { Quota }): Node
	local function now(): Quota?
		for _, q in list() do
			if q.id == id then
				return q
			end
		end
		return nil
	end
	local function name(): string
		local q = now()
		return if q then q.name else ""
	end
	local function left(): number
		local q = now()
		return if q then q.left else 0
	end
	local function open()
		route.settings("providers")
	end
	return ui.row {
		class = "quota",
		role = "button",
		label = function(): string
			return locale.s("shell.quota.label", { name = name(), percent = percent(left()) })
		end,
		focusable = true,
		focus = control.ring,
		w_full = true,
		shrink = 0,
		h = LINE,
		pl = "$space.1",
		pr = "$space.2",
		gap = "$space.2",
		items = "center",
		rounded = "$radius.sm",
		cursor = "pointer",
		hover = { bg = "$hover" },
		tooltip = Tooltip {
			function(): string
				local q = now()
				local lines: { string } = {}
				for _, w in if q then q.windows else {} do
					table.insert(lines, locale.s("shell.quota.window", { window = w.label, percent = percent(1 - w.used) }))
				end
				return table.concat(lines, "\n")
			end,
		},
		on_click = open,
		on_key = function(e: any): boolean?
			if (e.key == "Enter" or e.key == " ") and not (e.cmd or e.ctrl or e.alt) then
				open()
				return true
			end
			return nil
		end,
		ui.text { name, literal = true, truncate = true, min_w = 44, font = "$font.mono", text_size = "$font.size.sm", color = "$text.secondary" },
		gauge(left),
		ui.div { grow = 1 },
		ui.text {
			function(): string
				return locale.s("shell.quota.left", { percent = percent(left()) })
			end,
			literal = true,
			shrink = 0,
			tabular = true,
			font = "$font.mono",
			text_size = "$font.size.sm",
			weight = function(): string
				return if left() <= 0.2 then "$font.weight.bold" else "$font.weight.regular"
			end,
			color = function(): string
				return if left() <= 0.2 then "$text.primary" else "$text.secondary"
			end,
		},
	}
end

function M.Quotas(): Node
	ui.effect(function()
		agents.watch_device("")
	end)
	local list = ui.computed(quotas)
	local ids = ui.computed(function(): { string }
		local out: { string } = {}
		for _, q in list:get() do
			table.insert(out, q.id)
		end
		return out
	end)
	return ui.show(
		function(): boolean
			return #ids:get() > 0
		end,
		ui.scroll {
			id = "quotas",
			role = "group",
			label = ui.t("shell.quota.title"),
			w_full = true,
			-- Past three, the rest scroll.
			max_h = LINE * 3,
			mb = "$space.1",
			fade = { 6, 6 },
			fade_overflow = true,
			ui.each(ids, function(id: string): Node
				return row(id, function(): { Quota }
					return list:get()
				end)
			end, {
				key = function(id: string): string
					return id
				end,
				w_full = true,
				gap = 0,
			}),
		}
	)
end

return M
