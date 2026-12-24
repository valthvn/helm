export type Option = { value: any, label: string | Message | () -> string }
export type Props = {
	value: State<any>,
	options: { Option },
	segment: number?,
	fill: boolean?,
	id: string?,
	label: Label?,
}

local H = 26
local TRACK_RADIUS = "$radius.md"

local motion = require("@self/motion")
local control = require("@self/control")

local recipe = ui.variants {
	base = {
		cursor = "pointer",
		rounded = "$radius.sm",
		focus = { outline = 1, outline_offset = -1, outline_color = "$focus.ring" },
	},
	variants = {
		chosen = {
			[true] = { color = "$text.primary" },
			[false] = { color = "$text.secondary", hover = { color = "$text.primary" } },
		},
	},
	defaults = { chosen = false },
}

return ui.component(function(props: Props): Node
	local value = props.value
	local fixed = props.segment
	local PAD = ui.theme.get("zeron.space.hair") :: number
	local index = ui.computed(function(): number
		local v = value:get()
		for i, option in props.options do
			if option.value == v then
				return i - 1
			end
		end
		return 0
	end)
	local segments: { Node } = {}
	local refs: { any } = {}
	for _, option in props.options do
		local function chosen(): boolean
			return value:get() == option.value
		end
		local ref = ui.ref()
		table.insert(refs, ref)
		table.insert(
			segments,
			ui.div {
				ref = ref,
				role = "radio",
				checked = chosen,
				focusable = true,
				variants = recipe { chosen = chosen },
				w = if props.fill then nil else fixed,
				grow = if props.fill then 1 else nil,
				basis = if props.fill then 0 else nil,
				min_w = if props.fill then 0 else nil,
				px = if fixed or props.fill then nil else "$space.3",
				shrink = if props.fill then 1 else 0,
				h_full = true,
				items = "center",
				justify = "center",
				on_click = function()
					value:set(option.value)
				end,
				on_key = function(e)
					if e.key == " " or e.key == "Enter" then
						value:set(option.value)
						return true
					end
					return false
				end,
				ui.text {
					option.label,
					literal = true,
					text_size = "$font.size.sm",
					weight = "$font.weight.medium",
				},
			}
		)
	end
	local function width(i: number): number
		return refs[i].width or 0
	end
	local function measured(): boolean
		for i in refs do
			if width(i) <= 0 then
				return false
			end
		end
		return true
	end
	-- What springs is which segment the thumb is on, not its size: it follows a track resized under it at once.
	local bound = index:peek()
	local at = ui.use_state(bound)
	local stop: (() -> number)? = nil
	ui.effect(function()
		local to = index:get()
		if to == bound then
			return
		end
		bound = to
		local speed = if stop then stop() else 0
		stop = nil
		if motion.reduced_now() then
			at:set(to)
		else
			stop = ui.spring_to(at, to, { stiffness = 380, damping = 30, velocity = speed })
		end
	end)
	ui.on_cleanup(function()
		if stop then
			stop()
		end
	end)
	local function between(of: (number) -> number): number
		local place = at:get()
		local from = math.clamp(math.floor(place), 0, math.max(#refs - 2, 0))
		local a = of(from + 1)
		return if refs[from + 2] then a + (of(from + 2) - a) * (place - from) else a
	end
	local function left(i: number): number
		local x = 0
		for j = 1, i - 1 do
			x += width(j)
		end
		return x
	end
	local track: ContainerProps = {
		role = "radiogroup",
		id = props.id,
		label = props.label,
		h = H,
		shrink = 0,
		w_full = props.fill or nil,
		w = if props.fill
			then nil
			elseif fixed then fixed * #props.options + PAD * 2
			else function(): number?
				if not measured() then
					return nil
				end
				local sum = PAD * 2
				for i in refs do
					sum += width(i)
				end
				return sum
			end,
		relative = true,
		bg = "$zeron.secondary.bg",
		ui.show(
			measured,
			ui.div {
				id = if props.id then `{props.id}-thumb` else nil,
				absolute = true,
				left = PAD,
				top = PAD,
				h = H - PAD * 2,
				rounded = ui.raw(control.nest(TRACK_RADIUS, PAD), "the track's corner less the thumb's inset: concentric"),
				bg = "$zeron.segmented.thumb",
				w = function(): number
					return between(width)
				end,
				x = function(): number
					return between(left)
				end,
			}
		),
		table.unpack(segments),
	}
	control.contain(track, { radius = TRACK_RADIUS, inset = "$zeron.space.hair" })
	return ui.row(track)
end)
