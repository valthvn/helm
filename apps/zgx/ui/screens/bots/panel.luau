-- The right panel in the Messages layout: the Bot's face and name, then its mission, Routines,
-- memory and what it may do alone or with the person's approval.

local ds = require("@ds")
local dots = require("@ds/dots")
local locale = require("@ds/locale")
local bots = require("@account/bots")
local Routines = require("@app/screens/bots/routines")
local Memory = require("@app/screens/bots/memory")

local M = {}

local function separator(): Node
	return dots.Rule()
end

local function label(key: string): Node
	return ui.text {
		locale.t(key),
		literal = true,
		text_size = "$font.size.md",
		line_height = "$font.line.md",
		color = "$text.tertiary",
	}
end

local function body(words: (string | (() -> string))?, key: string?): Node
	return ui.text {
		if key then locale.t(key) else words,
		literal = true,
		w_full = true,
		wrap = true,
		text_size = "$font.size.lg",
		line_height = 21,
		color = "$text.primary",
	}
end

local function memory_block(bot_id: string, memory_open: State<boolean>): Node
	local lines = ui.computed(function(): { string }?
		return Memory.lines(bot_id)
	end)
	local first = ui.computed(function(): { string }
		local out: { string } = {}
		for i = 1, math.min(3, #(lines:get() or {})) do
			out[i] = lines:get()[i]
		end
		return out
	end)
	return ui.column {
		w_full = true,
		gap = "$space.1",
		ui.row {
			w_full = true,
			items = "center",
			label("bots.panel.memory"),
			ui.div { grow = 1 },
			ds.IconButton {
				id = "bot-memory-manage",
				icon = "eye",
				label = ui.t("bots.memory.manage"),
				size = "sm",
				tone = "quiet",
				on_click = function()
					memory_open:set(true)
				end,
			},
		},
		ui.show(function(): boolean
			return lines:get() == nil
		end, ui.text {
			locale.t("bots.memory.loading"),
			literal = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
		ui.show(function(): boolean
			return lines:get() ~= nil and #lines:get() == 0
		end, ui.text {
			locale.t("bots.memory.empty"),
			literal = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
		ui.show(function(): boolean
			return #first:get() > 0
		end, ui.column {
			w_full = true,
			gap = "$space.1",
			ui.each(first, function(line: string): Node
				return body(function(): string
					return line
				end)
			end, {
				key = function(line: string): string
					return line
				end,
				w_full = true,
			}),
		}),
		ui.show(function(): boolean
			return #(lines:get() or {}) > 3
		end, ui.text {
			function(): string
				return locale.s("bots.memory.more", { n = tostring(#(lines:get() or {}) - 3) })
			end,
			literal = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
	}
end

function M.Panel(bot_id: string): Node
	local memory_open = ui.use_state(false)
	ui.effect(function()
		Memory.load(bot_id)
	end)
	local bot = ui.computed(function(): bots.Bot?
		return bots.by_id(bot_id)
	end)
	local content: Node = ui.div {}
	if bot:peek() then
		local b = bot:peek()
		content = ui.scroll {
			id = "bot-messages-scroll",
			w_full = true,
			h_full = true,
			fade = { 10, 18 },
			fade_overflow = true,
			ui.column {
				id = "bot-panel-content",
				w_full = true,
				px = "$space.5",
				pt = "$space.5",
				pb = "$space.5",
				gap = "$space.4",
				items = "center",
				ds.BotFace {
					face = b.face,
					size = 112,
					working = function(): boolean
						local now = bot:get()
						return now ~= nil and now.state == "working" and not now.paused
					end,
				},
				ui.text {
					function(): string
						local now = bot:get()
						return if now then now.name else ""
					end,
					literal = true,
					max_w = "100%",
					align = "center",
					wrap = true,
					text_size = ui.raw(18, "the approved Bot name size in the panel"),
					line_height = 24,
					weight = "$font.weight.semibold",
					color = "$text.primary",
				},
				ui.column {
					w_full = true,
					gap = "$space.1",
					label("bots.panel.mission"),
					body(function(): string
						local now = bot:get()
						return if now then now.mission else ""
					end),
				},
				separator(),
				ui.column {
					w_full = true,
					gap = "$space.2",
					label("bots.panel.routines"),
					Routines.Panel(bot_id, function(): boolean
						local now = bot:get()
						return now ~= nil and now.paused
					end),
				},
				separator(),
				memory_block(bot_id, memory_open),
				separator(),
				ui.column {
					w_full = true,
					gap = "$space.1",
					label("bots.panel.auto"),
					body(nil, "bots.panel.auto_body"),
					ui.div { h = "$space.1", shrink = 0 },
					label("bots.panel.ask"),
					body(nil, "bots.panel.ask_body"),
				},
			},
		}
	end
	return ui.column {
		id = "bot-panel",
		w_full = true,
		h_full = true,
		relative = true,
		content,
		ui.div {
			absolute = true,
			top = ui.raw(20, "the panel's top inset"),
			right = ui.raw(20, "the panel's end inset"),
			ds.IconButton {
				id = "bot-panel-edit",
				icon = "pen",
				label = ui.t("bots.edit"),
				size = "sm",
				tone = "quiet",
				on_click = function()
					local now = bot:peek()
					if not now then
						return
					end
					local ok, form = pcall(require, "@app/screens/bots/form")
					if ok and form and form.edit then
						form.edit(now)
					end
				end,
			},
		},
		Memory.Manage(bot_id, memory_open),
	}
end

return M
