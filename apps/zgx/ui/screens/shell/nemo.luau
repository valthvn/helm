-- Nemo, at the top of the left column: the captain's portrait, name and whether you're on a call with them. Pressing the card goes to their page.

local control = require("@ds/control")
local route = require("@app/screens/shell/route")

local M = {}

export type PortraitProps = { size: number | () -> number, large: boolean?, id: string? }

-- The portrait is a dither with its own dots (tools/nemo_portrait.py): "small" is drawn for 52 points, "large" for 100 and up.
function M.Portrait(props: PortraitProps): Node
	return ui.div {
		id = props.id,
		w = props.size,
		h = props.size,
		shrink = 0,
		overflow = "hidden",
		rounded = "$radius.full",
		border = 1,
		border_color = "$border",
		ui.image {
			src = if props.large then "assets/nemo/large.png" else "assets/nemo/small.png",
			w = "100%",
			h = "100%",
			fit = "cover",
			label = ui.t("shell.nemo.portrait"),
		},
	}
end

function M.Card(): Node
	local function here(): boolean
		return route.chat:get().name == "home"
	end
	return ui.row {
		id = "nemo-card",
		role = "button",
		label = ui.t("shell.nemo.open"),
		focusable = true,
		focus = control.ring,
		w_full = true,
		shrink = 0,
		p = "$space.2",
		gap = "$space.3",
		items = "center",
		rounded = "$radius.lg",
		cursor = "pointer",
		bg = function(): string
			return if here() then "$zeron.selected.flat.bg" else "transparent"
		end,
		hover = { bg = "$hover" },
		on_click = function()
			route.new_chat()
		end,
		on_key = function(e: any): boolean?
			if (e.key == "Enter" or e.key == " ") and not (e.cmd or e.ctrl or e.alt) then
				route.new_chat()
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
			ui.text { ui.t("shell.nemo.off_call"), truncate = true, text_size = "$font.size.xs", color = "$text.tertiary" },
		},
	}
end

return M
