local RollText = require("@self/roll_text")
local status = require("@self/status")
local locale = require("@self/locale")

export type Props = { since: number | () -> number, seed: number?, sending: (() -> boolean)? }

local WORDS = {
	"ds.working.words.steering",
	"ds.working.words.thinking",
	"ds.working.words.charting",
	"ds.working.words.sounding",
	"ds.working.words.hoisting",
	"ds.working.words.trimming",
	"ds.working.words.tacking",
	"ds.working.words.rigging",
	"ds.working.words.anchoring",
	"ds.working.words.navigating",
	"ds.working.words.lookout",
	"ds.working.words.stars",
}
local ROTATE = 7

return ui.component(function(props: Props): Node
	local now = ui.use_state(ui.now() / 1000)
	local shown = true
	ui.every(1000, function()
		if shown then
			now:set(ui.now() / 1000)
		end
	end)
	local seed = props.seed or 0
	local function since(): number
		local given: any = props.since
		if type(given) == "function" then
			local call: () -> number = given
			return call()
		end
		return given
	end
	local function sending(): boolean
		return props.sending ~= nil and props.sending()
	end
	local function seconds(): number
		return math.max(0, math.floor(now:get() - since()))
	end
	return ui.row {
		h = 26,
		gap = "$space.2",
		items = "center",
		selectable = false,
		label = locale.t("ds.working.label"),
		on_visible = function(visible: boolean)
			local was = shown
			shown = visible
			if visible and not was then
				now:set(ui.now() / 1000)
			end
		end,
		status.StatusIcon { kind = "working", size = 16 },
		RollText {
			function(): string
				if sending() then
					return locale.s("ds.working.sending")
				end
				local word = WORDS[(seed + seconds() // ROTATE) % #WORDS + 1]
				return locale.s("ds.working.word", { word = locale.s(word) })
			end,
			rolls = function(): boolean
				return shown
			end,
			glide = false,
			text_size = "$font.size.md",
			color = "$text.secondary",
		},
		ui.text {
			function(): string
				return if sending() then "" else status.elapsed(seconds())
			end,
			tabular = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		},
	}
end)
