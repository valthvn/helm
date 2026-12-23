-- What is left of each subscription, at the foot of the left column: one row an account, by the window that will run out first.

local agents = require("@account/agents")
local control = require("@ds/control")
local locale = require("@ds/locale")
local progress = require("@ds/progress")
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
	return ui.column {
		class = "quota",
		role = "button",
		label = function(): string
			return locale.s("shell.quota.label", { name = name(), percent = percent(left()) })
		end,
		focusable = true,
		focus = control.ring,
		w_full = true,
		shrink = 0,
		px = "$space.2",
		py = "$space.1",
		gap = "$space.1",
		rounded = "$radius.lg",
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
		ui.row {
			w_full = true,
			gap = "$space.2",
			items = "center",
			ui.text { name, literal = true, grow = 1, min_w = 0, truncate = true, text_size = "$font.size.xs", color = "$text.secondary" },
			ui.text {
				function(): string
					return locale.s("shell.quota.left", { percent = percent(left()) })
				end,
				literal = true,
				shrink = 0,
				tabular = true,
				text_size = "$font.size.xs",
				color = "$text.tertiary",
			},
		},
		progress.ProgressBar {
			value = left,
			size = "thin",
			w_full = true,
			label = name :: any,
			tone = function(): any
				local v = left()
				return if v <= 0.05 then "danger" elseif v <= 0.2 then "warning" else "neutral"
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
		ui.column {
			id = "quotas",
			role = "group",
			label = ui.t("shell.quota.title"),
			w_full = true,
			shrink = 0,
			pb = "$space.1",
			ui.each(ids, function(id: string): Node
				return row(id, function(): { Quota }
					return list:get()
				end)
			end, {
				key = function(id: string): string
					return id
				end,
			}),
		}
	)
end

return M
