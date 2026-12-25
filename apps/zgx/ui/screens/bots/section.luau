-- The Bots block under Nemo: Faces in a three-wide grid, or Messages with the latest news.

local ds = require("@ds")
local control = require("@ds/control")
local dots = require("@ds/dots")
local locale = require("@ds/locale")
local bots = require("@account/bots")
local route = require("@app/screens/shell/route")
local appearance = require("@app/screens/shell/appearance")
local room = require("@app/screens/shell/nemo").room
local format = require("@app/screens/bots/format")

local M = {}

local FACE_W, FACE_H, FACE_GAP = 78, 100, 6
local ROW_H, ROW_GAP = 50, 2
local refs: { [string]: Ref } = {}

local function ref_of(id: string): Ref
	local here = refs[id]
	if not here then
		here = ui.ref()
		refs[id] = here
	end
	return here
end

local function focus(id: string)
	local here = refs[id]
	local el = if here then here:peek() else nil
	if el then
		el:focus()
	end
end

local function shown_rows(faces: boolean): number
	local h = room:get()
	if faces then
		return if h >= 900 then 3 elseif h >= 620 then 2 else 1
	end
	return if h >= 620 then 3 elseif h >= 460 then 2 else 1
end

local function open(bot: bots.Bot)
	route.open_session(bot.chat_id)
end

local function form(): any?
	local ok, found = pcall(require, "@app/screens/bots/form")
	return if ok then found else nil
end

local function edit(bot: bots.Bot?)
	local found = form()
	if not found then
		return
	end
	if bot then
		found.edit(bot)
	else
		found.open()
	end
end

local function keys(bot: bots.Bot, at: number, faces: boolean)
	return function(e: any): boolean?
		if (e.key == "Enter" or e.key == " ") and not (e.cmd or e.ctrl or e.alt) then
			open(bot)
			return true
		end
		local list = bots.now:peek().bots
		local to: number? = nil
		if e.key == "ArrowLeft" and faces then
			to = math.max(1, at - 1)
		elseif e.key == "ArrowRight" and faces then
			to = math.min(#list, at + 1)
		elseif e.key == "ArrowUp" then
			to = at - (if faces then 3 else 1)
		elseif e.key == "ArrowDown" then
			to = at + (if faces then 3 else 1)
		elseif e.key == "Home" then
			to = 1
		elseif e.key == "End" then
			to = #list
		end
		if to and to >= 1 and to <= #list then
			focus(list[to].id)
			return true
		end
		return nil
	end
end

local function selected(bot: bots.Bot): boolean
	local now = route.current:get()
	return now.name == "session" and now.session == bot.chat_id
end

local function face_badge(bot: bots.Bot): Node?
	local working = bot.state == "working" and not bot.paused
	local count = if working then nil else format.badge(bot)
	if not working and count == nil then
		return nil
	end
	local mark = if working
		then ui.div {
			id = `bot-tile-dot-{bot.id}`,
			w = 9,
			h = 9,
			rounded = "$radius.full",
			bg = "$accent",
			aria_hidden = true,
		}
		else ui.div {
			id = `bot-tile-badge-{bot.id}`,
			min_w = 19,
			h = 19,
			px = ui.raw(4, "a one-digit pill's room round the number"),
			items = "center",
			justify = "center",
			rounded = "$radius.full",
			bg = "$accent",
			color = "$accent.text",
			ui.text {
				tostring(count or ""),
				literal = true,
				text_size = "$font.size.sm",
				weight = "$font.weight.semibold",
				tabular = true,
			},
		}
	return ui.div {
		absolute = true,
		right = ui.raw(5, "the badge's inset from the tile's corner"),
		top = ui.raw(5, "the badge's inset from the tile's corner"),
		items = "center",
		justify = "center",
		mark,
	}
end

local function tile(bot: bots.Bot, at: number): Node
	return ds.Surface {
		id = `bot-tile-{bot.id}`,
		class = "bot-tile",
		ref = ref_of(bot.id),
		role = "button",
		label = function(): string
			return format.label(bot)
		end,
		focusable = true,
		focus = control.ring,
		depth = "flat",
		interactive = true,
		selected = function(): boolean
			return selected(bot)
		end,
		cursor = "pointer",
		w = FACE_W,
		h = FACE_H,
		shrink = 0,
		rounded = ui.raw(9, "the Bot tile's corner, as approved"),
		pt = ui.raw(9, "the room above a 52-point face"),
		gap = ui.raw(5, "between a face and its name"),
		items = "center",
		relative = true,
		on_click = function()
			open(bot)
		end,
		on_key = keys(bot, at, true),
		ds.BotFace {
			face = bot.face,
			size = 52,
			working = function(): boolean
				return bot.state == "working" and not bot.paused
			end,
		},
		ui.text {
			bot.name,
			literal = true,
			truncate = true,
			max_w = 68,
			align = "center",
			text_size = "$font.size.md",
			line_height = "$font.line.sm",
			weight = "$font.weight.medium",
			color = "$text.primary",
		},
		face_badge(bot),
	}
end

local function row(bot: bots.Bot, at: number): Node
	return ds.Surface {
		id = `bot-row-{bot.id}`,
		class = "bot-row",
		ref = ref_of(bot.id),
		role = "button",
		label = function(): string
			return format.label(bot)
		end,
		focusable = true,
		focus = control.ring,
		depth = "flat",
		interactive = true,
		selected = function(): boolean
			return selected(bot)
		end,
		cursor = "pointer",
		w_full = true,
		h = ROW_H,
		shrink = 0,
		rounded = ui.raw(7, "the Bot row's corner, as approved"),
		px = "$space.2",
		on_click = function()
			open(bot)
		end,
		on_key = keys(bot, at, false),
		ui.row {
			w_full = true,
			h_full = true,
			gap = "$zeron.space.snug",
			items = "center",
			ds.BotFace {
				id = `bot-row-face-{bot.id}`,
				face = bot.face,
				size = 34,
				working = function(): boolean
					return bot.state == "working" and not bot.paused
				end,
			},
			ui.column {
				grow = 1,
				min_w = 0,
				gap = "$zeron.space.hair",
				ui.row {
					w_full = true,
					gap = "$space.2",
					items = "center",
					ui.text {
						id = `bot-row-name-{bot.id}`,
						bot.name,
						literal = true,
						truncate = true,
						grow = 1,
						min_w = 0,
						text_size = "$font.size.lg",
						line_height = 19,
						weight = "$font.weight.medium",
						color = "$text.primary",
					},
					ui.text {
						id = `bot-row-state-{bot.id}`,
						function(): string
							return format.state_word(bot)
						end,
						literal = true,
						shrink = 0,
						font = "$font.mono",
						text_size = "$font.size.sm",
						color = "$text.secondary",
						tabular = true,
					},
				},
				ui.text {
					id = `bot-row-preview-{bot.id}`,
					function(): string
						return format.preview(bot)
					end,
					literal = true,
					w_full = true,
					min_w = 0,
					truncate = true,
					text_size = ui.raw(12.5, "the approved Bot message preview size"),
					line_height = 17,
					color = "$text.tertiary",
				},
			},
		},
	}
end

local function faces_list(list: { bots.Bot }): Node
	local rows: { Node } = {}
	for i = 1, #list, 3 do
		local line: { Node } = {}
		for j = i, math.min(i + 2, #list) do
			table.insert(line, tile(list[j], j))
		end
		table.insert(
			rows,
			ui.row {
				w_full = true,
				shrink = 0,
				gap = ui.raw(FACE_GAP, "between Bot tiles"),
				pl = ui.raw(5, "the faces' inset in the column"),
				items = "start",
				table.unpack(line),
			}
		)
	end
	local n = shown_rows(true)
	return ui.scroll {
		id = "bots-list",
		role = "group",
		label = ui.t("bots.title"),
		w_full = true,
		max_h = n * FACE_H + (n - 1) * FACE_GAP,
		fade = { 8, 8 },
		fade_overflow = true,
		ui.column {
			w_full = true,
			shrink = 0,
			gap = ui.raw(FACE_GAP, "between Bot face rows"),
			table.unpack(rows),
		},
	}
end

local function messages_list(list: { bots.Bot }): Node
	local n = shown_rows(false)
	local rows: { Node } = {}
	for i, bot in list do
		table.insert(rows, row(bot, i))
	end
	return ui.scroll {
		id = "bots-list",
		role = "group",
		label = ui.t("bots.title"),
		w_full = true,
		max_h = n * ROW_H + (n - 1) * ROW_GAP,
		fade = { 8, 8 },
		fade_overflow = true,
		ui.column {
			w_full = true,
			shrink = 0,
			gap = ui.raw(ROW_GAP, "between Bot message rows"),
			table.unpack(rows),
		},
	}
end

function M.Section(): Node
	local signature = ui.computed(function(): string
		local now = bots.now:get()
		local layout = appearance.bots:get()
		local parts = { layout, tostring(shown_rows(layout == "faces")) }
		for _, bot in now.bots do
			table.insert(
				parts,
				`{bot.id}:{bot.name}:{bot.face}:{bot.mission or ""}:{bot.state or ""}:{tostring(bot.paused)}:{tostring(bot.unread or 0)}:{tostring(bot.next_at or 0)}:{bot.preview or ""}:{bot.preview_kind or ""}`
			)
		end
		return table.concat(parts, "|")
	end)
	local body = ui.presence(signature, function(): Node
		local list = bots.now:peek().bots
		if #list == 0 then
			return ui.text {
				locale.t("bots.empty"),
				literal = true,
				w_full = true,
				wrap = true,
				shrink = 0,
				px = "$space.1",
				text_size = "$font.size.sm",
				line_height = "$font.line.sm",
				color = "$text.tertiary",
			}
		end
		return if appearance.bots:peek() == "faces" then faces_list(list) else messages_list(list)
	end)
	return ui.column {
		id = "bots-section",
		w_full = true,
		shrink = 0,
		gap = "$space.1",
		ui.row {
			id = "bots-head",
			w_full = true,
			h = 24,
			shrink = 0,
			px = "$space.2",
			gap = "$space.2",
			items = "center",
			ui.text {
				locale.t("bots.title"),
				literal = true,
				grow = 1,
				text_size = "$font.size.lg",
				weight = "$font.weight.semibold",
				color = "$text.primary",
			},
			ds.IconButton {
				id = "bots-add",
				icon = "plus",
				label = ui.t("bots.new"),
				size = "sm",
				tone = "quiet",
				on_click = function()
					edit(nil)
				end,
			},
		},
		body,
		ui.div {
			w_full = true,
			shrink = 0,
			px = "$space.1",
			dots.Rule(),
		},
	}
end

return M
