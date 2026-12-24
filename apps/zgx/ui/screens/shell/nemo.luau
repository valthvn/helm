-- Nemo, at the top of the left column: the captain's portrait, name and whether you're on a call with them. Pressing the card opens their conversation.

local api = require("@account/nemo")
local control = require("@ds/control")
local Captain = require("@ds/captain").Captain
local locale = require("@ds/locale")
local route = require("@app/screens/shell/route")

local M = {}

-- Their face, which shows what they are doing.
function M.Portrait(props: { size: number | () -> number, large: boolean?, id: string? }): Node
	return Captain { id = props.id, size = props.size, large = props.large, mood = api.mood }
end

-- Loaded when pressed: the conversation's page needs this portrait.
local function open()
	local nemo: any = require("@app/screens/chat/nemo")
	nemo.open()
end

local MOODS = { idle = "off_call", listening = "listening", thinking = "thinking", speaking = "speaking" }

local function waits(): boolean
	return #api.asks:get() > 0
end

function M.Card(): Node
	local function here(): boolean
		return route.is_nemo(route.chat:get().session)
	end
	return ui.row {
		w_full = true,
		shrink = 0,
		pr = "$space.2",
		items = "center",
		rounded = "$radius.lg",
		bg = function(): string
			return if here() then "$zeron.selected.flat.bg" else "transparent"
		end,
		hover = { bg = "$hover" },
		ui.row {
			id = "nemo-card",
			role = "button",
			label = ui.t("shell.nemo.open"),
			focusable = true,
			focus = control.ring,
			grow = 1,
			min_w = 0,
			p = "$space.2",
			gap = "$space.3",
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
			M.Portrait { size = 52 },
			ui.column {
				grow = 1,
				min_w = 0,
				gap = "$zeron.space.hair",
				ui.text { "Nemo", literal = true, text_size = "$font.size.md", weight = "$font.weight.semibold", color = "$text.primary" },
				ui.text {
					function(): string
						local mood = api.mood()
					if waits() then
						return locale.s("shell.nemo.waits")
					elseif mood == "idle" and api.on_call() then
						return locale.s(if api.line:get().muted then "shell.nemo.muted" else "shell.nemo.listening")
					end
					return locale.s(`shell.nemo.{MOODS[mood]}`)
					end,
					truncate = true,
					text_size = "$font.size.xs",
					color = function(): string
						return if waits() then "$zeron.status.approval" else "$text.tertiary"
					end,
				},
			},
		},
		require("@app/screens/shell/call").Buttons(),
	}
end

return M
