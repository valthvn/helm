local Icon = require("@self/icon")
local IconButton = require("@self/icon_button").IconButton
local Badge = require("@self/badge").Badge
local Button = require("@self/button")
local control = require("@self/control")
local SelectionMenu = require("@self/selection_menu")
local locale = require("@self/locale")

local M = {}

export type Option = { value: string, label: string, detail: string? }
export type Question = {
	header: string?,
	text: string,
	options: { Option },
	multi: boolean?,
	page: number?,
	pages: number?,
}
export type QuestionProps = {
	question: Question,
	chosen: State<{ [string]: boolean }>,
	on_pick: ((value: string) -> ())?,
	on_close: (() -> ())?,
	closes_on_escape: (() -> boolean)?,
}

export type Approval = {
	-- Which kind it is, unless it brings its own title.
	what: ("command" | "edit" | "other")?,
	title: string?,
	command: string?,
	cwd: string?,
	device: string?,
	detail: string?,
	agent: string?,
	reason: string?,
	-- When nobody's answer becomes a refusal, in seconds.
	["until"]: number?,
	for_task: boolean?,
}
export type ApprovalProps = {
	approval: Approval,
	can_always: () -> boolean,
	on_approve: ((scope: "once" | "always") -> ())?,
	on_deny: (() -> ())?,
}

local function head(kind: string | () -> string, page: string?, on_close: (() -> ())?, close_hint: (() -> string)?): Node
	return ui.row {
		h = 28,
		items = "center",
		gap = "$space.2",
		ui.text {
			function(): string
				return string.upper(if type(kind) == "function" then kind() else kind)
			end,
			text_size = "$font.size.xs",
			line_height = "$font.line.xs",
			weight = "$font.weight.medium",
			letter_spacing = 0.6,
			color = "$text.tertiary",
		},
		if page then Badge { page, size = "sm", tabular = true } else nil,
		ui.div { grow = 1 },
		if on_close
			then IconButton {
				icon = "close",
				label = locale.t("ds.composer_ask.close"),
				tooltip = if close_hint then close_hint() else locale.s("ds.composer_ask.close"),
				size = "sm",
				tone = "quiet",
				mr = ui.raw(-4, "the ×'s glyph sits on the text's edge, its box past it"),
				on_click = on_close,
			}
			else nil,
	}
end

local function key(n: number): Node
	return ui.div {
		w = "$zeron.composer.option.key",
		h = "$zeron.composer.option.key",
		shrink = 0,
		items = "center",
		justify = "center",
		rounded = "$zeron.composer.option.key_radius",
		bg = "$zeron.secondary.bg",
		ui.text {
			tostring(n),
			text_size = "$font.size.xs",
			weight = "$font.weight.medium",
			tabular = true,
			color = "$text.secondary",
		},
	}
end

M.Question = ui.component(function(props: QuestionProps): Node
	local q = props.question
	local chosen = props.chosen
	local function picked(v: string): boolean
		return chosen:get()[v] == true
	end
	local rows: { Node } = {}
	for i, o in q.options do
		local function on(): boolean
			return picked(o.value)
		end
		table.insert(
			rows,
			ui.row {
				mx = ui.raw(-8, "the row's wash hangs a step past the text's edge"),
				pl = "$space.2",
				pr = "$space.2",
				py = "$zeron.space.tight",
				gap = "$zeron.space.snug",
				items = "center",
				rounded = "$zeron.composer.option.radius",
				role = if q.multi then "checkbox" else "radio",
				checked = on,
				label = o.label,
				focusable = true,
				cursor = "pointer",
				bg = "#00000000",
				border = 1,
				border_over = true,
				border_color = function()
					return if on() then "$zeron.composer.option.ring" else "#00000000"
				end,
				hover = { bg = "$hover" },
				active = { bg = "$pressed" },
				focus = control.ring,
				on_click = function()
					if props.on_pick then
						props.on_pick(o.value)
					end
				end,
				on_key = function(e)
					if e.key == " " or e.key == "Enter" then
						if props.on_pick then
							props.on_pick(o.value)
						end
						return true
					end
					return false
				end,
				if i <= 9 then key(i) else ui.div { w = "$zeron.composer.option.key", shrink = 0 },
				ui.column {
					grow = 1,
					min_w = 0,
					gap = 0,
					ui.text {
						o.label,
						literal = true,
						wrap = true,
						text_size = "$font.size.md",
						line_height = "$font.line.md",
						weight = "$font.weight.medium",
						color = "$text.primary",
					},
					if o.detail
						then ui.text {
							o.detail,
							literal = true,
							wrap = true,
							text_size = "$font.size.sm",
							line_height = "$font.line.sm",
							color = "$text.tertiary",
						}
						else nil,
				},
				ui.div {
					w = 14,
					shrink = 0,
					items = "center",
					color = "$accent",
					ui.show(on, Icon { name = "check", size = 14 }),
				},
			}
		)
	end
	local page = if q.pages and q.pages > 1 then `{q.page or 1}/{q.pages}` else nil
	return ui.column {
		w_full = true,
		px = "$space.4",
		pt = "$space.2",
		gap = "$space.1",
		head(q.header or function(): string
			return locale.s("ds.composer_ask.question")
		end, page, props.on_close, if props.closes_on_escape
			then function()
				return locale.s(if (props.closes_on_escape :: () -> boolean)() then "ds.composer_ask.close_esc" else "ds.composer_ask.close")
			end
			else nil),
		ui.column {
			pb = "$space.2",
			gap = "$zeron.space.hair",
			ui.text {
				q.text,
				literal = true,
				wrap = true,
				text_size = "$font.size.lg",
				line_height = "$font.line.lg",
				weight = "$font.weight.medium",
				color = "$text.primary",
			},
			if q.multi
				then ui.text { locale.t("ds.composer_ask.multi"), text_size = "$font.size.sm", line_height = "$font.line.sm", color = "$text.tertiary" }
				else nil,
		},
		ui.column { w_full = true, gap = "$zeron.space.hair", role = if q.multi then "group" else "radiogroup", label = q.text, table.unpack(rows) },
	}
end)

-- One thing the request says of itself: its name, then its words.
local function fact(name: Message, words: string, mono: boolean?): Node
	return ui.row {
		w_full = true,
		gap = "$space.3",
		items = "start",
		ui.text { name, w = 72, shrink = 0, text_size = "$font.size.sm", line_height = "$font.line.sm", color = "$text.tertiary" },
		ui.text {
			words,
			literal = true,
			wrap = true,
			grow = 1,
			min_w = 0,
			font = if mono then "$font.mono" else nil,
			text_size = "$font.size.sm",
			line_height = "$font.line.sm",
			color = "$text.secondary",
		},
	}
end

-- What becomes of it when nobody answers, said again as time goes.
local function deadline(at: number): Node
	local now = ui.use_state(os.time())
	ui.every(15000, function()
		now:set(os.time())
	end)
	return ui.text {
		function(): string
			return locale.s("ds.composer_ask.refused_in", { n = math.max(1, math.ceil((at - now:get()) / 60)) })
		end,
		literal = true,
		shrink = 0,
		font = "$font.mono",
		text_size = "$font.size.sm",
		line_height = "$font.line.sm",
		color = "$text.tertiary",
		tabular = true,
	}
end

-- What the agent asks leave for, in place of the box to write in: what, why, where, and the answers.
M.Approval = ui.component(function(props: ApprovalProps): Node
	local a = props.approval
	local what = a.what or "other"
	return ui.column {
		w_full = true,
		px = "$space.4",
		pt = "$space.3",
		gap = "$space.2",
		role = "group",
		label = locale.t("ds.composer_ask.approval"),
		ui.row {
			w_full = true,
			gap = "$space.2",
			justify = "between",
			items = "center",
			ui.text {
				if a.agent then locale.s("ds.composer_ask.from", { agent = a.agent }) else locale.s("ds.composer_ask.approval"),
				literal = true,
				truncate = true,
				min_w = 0,
				font = "$font.mono",
				text_size = "$font.size.sm",
				line_height = "$font.line.sm",
				color = "$text.tertiary",
			},
			if a["until"] then deadline(a["until"]) else nil,
		},
		ui.text {
			a.title or locale.s(`ds.composer_ask.what.{what}`),
			literal = true,
			wrap = true,
			live = "polite",
			text_size = "$font.size.lg",
			line_height = "$font.line.lg",
			weight = "$font.weight.bold",
			color = "$text.primary",
		},
		if a.command
			then ui.scroll {
				w_full = true,
				max_h = 176,
				px = "$space.3",
				py = "$space.2",
				rounded = "$zeron.composer.chip.radius",
				bg = "$zeron.code.wash",
				border = 1,
				border_color = "$zeron.prose.code.edge",
				SelectionMenu { w_full = true, ui.text {
					a.command,
					literal = true,
					wrap = true,
					font = "$font.mono",
					text_size = "$zeron.prose.code.size",
					line_height = "$zeron.prose.code.line",
					color = "$text.primary",
				} },
			}
			else nil,
		if a.detail
			then ui.text { a.detail, literal = true, wrap = true, text_size = "$font.size.sm", line_height = "$font.line.sm", color = "$text.secondary" }
			else nil,
		ui.column {
			w_full = true,
			gap = "$zeron.space.hair",
			if a.reason then fact(locale.t("ds.composer_ask.why"), a.reason) else nil,
			if a.cwd then fact(locale.t("ds.composer_ask.where"), if a.device then `{a.cwd} · {a.device}` else a.cwd) else nil,
		},
		ui.row {
			w_full = true,
			pt = "$space.1",
			gap = "$space.2",
			wrap = true,
			Button {
				locale.t("ds.composer.allow"),
				size = "md",
				tone = "primary",
				on_click = function()
					if props.on_approve then
						props.on_approve("once")
					end
				end,
			},
			ui.show(props.can_always, Button {
				locale.t("ds.composer.always_allow"),
				size = "md",
				tone = "secondary",
				on_click = function()
					if props.on_approve then
						props.on_approve("always")
					end
				end,
			}),
			Button { locale.t("ds.composer.deny"), size = "md", tone = "secondary", on_click = props.on_deny },
		},
	}
end)

return M
