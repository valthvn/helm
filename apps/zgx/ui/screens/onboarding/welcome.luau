local ds = require("@ds")
local Onboarding = ds.Onboarding

local M = {}

local function scene(slug: string, back: string, ...: string): { ds.CardLayer }
	local layers: { ds.CardLayer } = { { src = `assets/cards/{slug}/{back}.webp`, depth = 0 } }
	for i, name in { ... } do
		table.insert(layers, { src = `assets/cards/{slug}/{name}.webp`, depth = i })
	end
	return layers
end

local CLOUD_TESTER: ds.CardBadge = { label = "Cloud Tester", style = "outline" }
M.MEMBERS = {
	noor = { number = 8, name = "Noor", since = "Sep 14, 2023", layers = scene("kelp", "back", "mid", "near", "detail"), holo = "starlight" },
	graham = { number = 51, name = "Graham", since = "Oct 4, 2023", layers = scene("violet-dusk", "sky", "far", "near"), holo = "aurora" },
	lin = { number = 117, name = "Lin", since = "Jan 12, 2024", layers = scene("dunes", "sky", "detail", "far", "near"), holo = "starlight" },
	ada = { number = 182, name = "Ada", since = "Mar 3, 2024", layers = scene("aurora", "sky", "far", "near"), holo = "secret", badges = { CLOUD_TESTER } },
	mateo = { number = 233, name = "Mateo", since = "Apr 21, 2024", layers = scene("forest", "back", "mid", "near", "detail"), holo = "reverse" },
	theo = { number = 306, name = "Theo", since = "Jun 18, 2024", layers = scene("blossom", "sky", "far", "near", "detail"), holo = "reverse" },
	priya = { number = 418, name = "Priya", since = "Aug 2, 2024", layers = scene("lighthouse", "sky", "far", "near"), holo = "glyph", badges = { CLOUD_TESTER } },
	yuki = { number = 589, name = "Yuki", since = "Oct 7, 2024", layers = scene("bamboo", "back", "mid", "near", "detail"), holo = "aurora" },
	elif = { number = 744, name = "Elif", since = "Dec 1, 2024", layers = scene("ravine", "back", "mid", "near", "detail"), holo = "glyph" },
	kofi = { number = 965, name = "Kofi", since = "Mar 9, 2025", layers = scene("violet-dusk", "sky", "far", "near"), holo = "secret" },
	jonas = { number = 1290, name = "Jonas", since = "Sep 9, 2025", layers = scene("canyon", "back", "mid", "near", "detail"), holo = "aurora" },
	sasha = { number = 1361, name = "Sasha", since = "Jan 20, 2026", layers = scene("aurora", "sky", "far", "near"), holo = "reverse" },
} :: { [string]: ds.CardMember }
local MEMBERS = M.MEMBERS

local TITLE = ui.t("onboarding.welcome.title")
local LINES = {
	ui.t("onboarding.welcome.lines.agents"),
	ui.t("onboarding.welcome.lines.local"),
	ui.t("onboarding.welcome.lines.account"),
}

local WORD, MEASURE = 184, 300

M.WALL = {
	z = 0.78,
	over = 36,
	column = {
		members = { MEMBERS.graham, MEMBERS.ada, MEMBERS.priya, MEMBERS.jonas },
		cycle = 104000,
		start = Onboarding.TITLEBAR,
	},
}

function M.card(w: number): { x: number, y: number, w: number, h: number }
	local cw, ch = 300 * M.WALL.z, 420 * M.WALL.z
	return { x = w + M.WALL.over - cw, y = M.WALL.column.start, w = cw, h = ch }
end

local arrived = ui.shared("onboarding.arrived", true)
local epoch = ui.shared("onboarding.epoch", 0)
local born = ui.state("wall_born", 0)

export type Wall = {
	build: () -> Node,
	intrudes: number,
}

function M.wall(): Wall
	local inset = ui.theme.get("space.6") :: number
	return {
		build = function()
			local handed = (epoch:peek() :: number) > 0
			local first = arrived:peek() and not handed and born:peek() == 0
			if first then
				born:set(ui.now())
			end
			return ds.CardWall.Wall {
				z = M.WALL.z,
				over = M.WALL.over,
				columns = { M.WALL.column },
				epoch = if first
					then nil
					elseif arrived:peek() and (not handed or born:peek() > 0) then function(): number?
						return born:get()
					end
					else function(): number?
						local at = epoch:get() :: number
						return if at > 0 then at else nil
					end,
				glint = function()
					return arrived:get() :: boolean
				end,
			}
		end,
		intrudes = ds.CardWall.width(M.WALL.z, 1) - M.WALL.over - inset,
	}
end

function M.screen(props: { on_start: () -> () }): Node
	local lines: { Node } = {}
	for _, l in LINES do
		table.insert(lines, ui.text { l, text_size = "$font.size.lg", line_height = "$font.line.lg", color = "$text.secondary", wrap = true })
	end
	local wall = M.wall()
	local inset = ui.theme.get("space.6") :: number
	local pad = ui.theme.get("space.4") :: number
	local room = ui.ref()
	return Onboarding.Step {
		center = true,
		continue = { label = ui.t("onboarding.welcome.start") :: any, on_click = props.on_start },
		ui.div { absolute = true, left = 0, right = 0, top = 0, bottom = 0, wall.build() },
		ui.column {
			ref = room,
			w_full = true,
			grow = 1,
			min_h = 0,
			items = "start",
			justify = "center",
			pointer_events = "none",
			ui.row {
				id = "words",
				w = function(): number
					return math.max(WORD, math.min(MEASURE + pad, (room.width or 680 - 2 * inset) - wall.intrudes - pad))
				end,
				items = "center",
				ui.column {
					id = "copy",
					grow = 1,
					min_w = WORD,
					max_w = MEASURE,
					ml = "$space.4",
					gap = "$space.5",
					ds.Text { TITLE, style = "display", heading = 1, wrap = true },
					ui.column { w_full = true, gap = "$space.2", table.unpack(lines) },
				},
			},
		},
	}
end

return M
