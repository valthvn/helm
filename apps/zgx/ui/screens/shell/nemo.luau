-- Nemo, at the top of the left column: the captain's portrait, what they say or ask, and the buttons to answer or call them. Pressing the portrait opens their conversation.

local ds = require("@ds")
local api = require("@account/nemo")
local control = require("@ds/control")
local Captain = require("@ds/captain").Captain
local locale = require("@ds/locale")
local route = require("@app/screens/shell/route")

local M = {}

-- How tall the column is, which decides how large the portrait can be.
M.room = ui.state("shell_nemo_room", 800)
local LARGE, MEDIUM, SMALL = 148, 96, 56

local function side(): number
	local h = M.room:get()
	return if h >= 700 then LARGE elseif h >= 540 then MEDIUM else SMALL
end

-- Their face, which shows what they are doing.
function M.Portrait(props: { size: number | () -> number, id: string? }): Node
	return Captain { id = props.id, size = props.size, mood = api.mood }
end

-- Loaded when pressed: the conversation's page needs this portrait.
local function page(): any
	return require("@app/screens/chat/nemo")
end
local function open()
	page().open()
end

local MOODS = { idle = "off_call", listening = "listening", thinking = "thinking", speaking = "speaking" }

local function asked(): api.Ask?
	return api.asks:get()[1]
end

local function says(): string
	local ask = asked()
	if ask then
		return locale.s(`chat.nemo.ask.{ask.what}`, { title = ask.title })
	end
	local mood = api.mood()
	if mood == "idle" and api.on_call() then
		return locale.s(if api.line:get().muted then "shell.nemo.muted" else "shell.nemo.listening")
	end
	return locale.s(`shell.nemo.{MOODS[mood]}`)
end

local function Answers(): Node
	local function allow()
		local ask = api.asks:peek()[1]
		if ask then
			page().answer(ask, true)
		end
	end
	return ui.row {
		id = "nemo-answers",
		role = "group",
		label = ui.t("chat.nemo.ask.label"),
		shrink = 0,
		gap = "$space.2",
		ui.show(function(): boolean
			local ask = asked()
			return ask ~= nil and ask.what == "discard"
		end, ds.Button { ui.t("shell.nemo.yes"), id = "nemo-yes", tone = "danger", size = "sm", on_click = allow }, ds.Button {
			ui.t("shell.nemo.yes"),
			id = "nemo-yes",
			tone = "primary",
			size = "sm",
			on_click = allow,
		}),
		ds.Button { ui.t("shell.nemo.see"), id = "nemo-see", tone = "secondary", size = "sm", on_click = open },
	}
end

function M.Card(): Node
	local function here(): boolean
		return route.is_nemo(route.chat:get().session)
	end
	return ui.column {
		id = "nemo-head",
		w_full = true,
		shrink = 0,
		gap = "$space.2",
		px = "$space.1",
		pb = "$space.2",
		ui.column {
			id = "nemo-card",
			role = "button",
			label = ui.t("shell.nemo.open"),
			focusable = true,
			focus = control.ring,
			w_full = true,
			shrink = 0,
			pt = "$space.1",
			gap = "$space.2",
			items = "center",
			rounded = "$radius.lg",
			cursor = "pointer",
			on_click = open,
			on_key = function(e: any): boolean?
				if (e.key == "Enter" or e.key == " ") and not (e.cmd or e.ctrl or e.alt) then
					open()
					return true
				end
				return nil
			end,
			M.Portrait { size = side },
			ui.text {
				says,
				id = "nemo-says",
				literal = true,
				live = "polite",
				w_full = true,
				px = "$space.1",
				wrap = true,
				lines = 3,
				text_size = "$font.size.md",
				line_height = "$font.line.md",
				weight = function(): string
					return if asked() or here() then "$font.weight.medium" else "$font.weight.regular"
				end,
				color = function(): string
					return if asked() or here() then "$text.primary" else "$text.secondary"
				end,
			},
		},
		ui.row {
			w_full = true,
			px = "$space.1",
			gap = "$space.2",
			items = "center",
			justify = "between",
			ui.show(function(): boolean
				return asked() ~= nil
			end, Answers, function(): Node
				return ds.Button { ui.t("shell.nemo.write"), id = "nemo-write", tone = "secondary", size = "sm", on_click = open }
			end),
			require("@app/screens/shell/call").Buttons(),
		},
	}
end

return M
