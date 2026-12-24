-- How hard a model thinks, one word a level: the row takes Left and Right, Home and End.

local control = require("@self/control")
local locale = require("@self/locale")

export type Level = { value: string, label: string }
export type Props = {
	value: State<string?>,
	levels: () -> { Level },
	on_change: (value: string) -> (),
	accessory: Node?,
}

return ui.component(function(props: Props): Node
	local levels = ui.computed(props.levels)
	local function step(to: (at: number, n: number) -> number)
		local list = levels:peek()
		local at = 1
		for i, l in list do
			if l.value == props.value:peek() then
				at = i
			end
		end
		local l = list[math.clamp(to(at, #list), 1, #list)]
		if l and l.value ~= props.value:peek() then
			props.on_change(l.value)
		end
	end
	return ui.row {
		w_full = true,
		min_h = 36,
		px = "$space.2",
		gap = "$space.2",
		items = "center",
		ui.text {
			locale.t("ds.model_picker.reasoning"),
			shrink = 0,
			font = "$font.mono",
			text_size = "$font.size.xs",
			color = "$text.tertiary",
		},
		ui.div {
			role = "group",
			label = locale.t("ds.model_picker.reasoning"),
			focusable = true,
			focus = control.ring,
			grow = 1,
			min_w = 0,
			rounded = "$radius.md",
			on_key = function(e: any): boolean
				if e.key == "ArrowLeft" or e.key == "ArrowDown" then
					step(function(at)
						return at - 1
					end)
				elseif e.key == "ArrowRight" or e.key == "ArrowUp" then
					step(function(at)
						return at + 1
					end)
				elseif e.key == "Home" then
					step(function()
						return 1
					end)
				elseif e.key == "End" then
					step(function(_, n)
						return n
					end)
				else
					return false
				end
				return true
			end,
			ui.each(levels, function(l: Level): Node
				local function on(): boolean
					return props.value:get() == l.value
				end
				return ui.button {
					label = l.label,
					role = "radio",
					checked = on,
					focusable = false,
					h = 26,
					px = "$space.2",
					items = "center",
					rounded = "$radius.md",
					text_size = "$font.size.sm",
					bg = function(): string
						return if on() then "$zeron.menu.selected" else "#00000000"
					end,
					color = function(): string
						return if on() then "$text.primary" else "$text.secondary"
					end,
					hover = { bg = "$hover", color = "$text.primary" },
					active = { bg = "$pressed" },
					on_click = function()
						props.on_change(l.value)
					end,
					ui.text { l.label, literal = true },
				}
			end, {
				key = function(l: Level): string
					return `{l.value}/{l.label}`
				end,
				direction = "row",
				wrap = true,
				justify = "end",
				gap = "$zeron.space.hair",
			}),
		},
		props.accessory,
	}
end)
