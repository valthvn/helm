-- A new chat: the page under the composer as it floats a little over the page's middle (screens/chat/composer).

local shared = require("@app/screens/chat/shared")
local EmptyState = require("@ds/empty_state")
local route = require("@app/screens/shell/route")
local boundary = require("@app/screens/shell/boundary")
local Nemo = require("@app/screens/shell/nemo")

-- How far the composer reaches over the page's middle, with the air Nemo keeps from it and from the top.
local COMPOSER_RISE, MARGIN = 128, 24
local LARGEST, SMALLEST = 200, 96

local function first_project(): Node
	return EmptyState {
		icon = "folder-with-files",
		title = ui.t("chat.home.title") :: any,
		body = ui.t("chat.home.body") :: any,
		action = {
			label = ui.t("chat.home.action") :: any,
			icon = "plus",
			on_click = function()
				local add: any = boundary.load("@app/screens/shell/add_project")
				if add then
					add.open()
				end
			end,
		},
	}
end

local function Home(): Node
	local zone = shared.drop_zone("home")
	local room = ui.use_state(0)
	local function portrait(): number
		local side = math.min(room:get() / 2 - COMPOSER_RISE - MARGIN, LARGEST)
		return if side >= SMALLEST then math.floor(side) else 0
	end
	return ui.column {
		id = "chat-home",
		hook = "chat.home",
		w_full = true,
		h_full = true,
		min_h = 0,
		relative = true,
		on_resize = function(size: { w: number, h: number })
			if math.abs(room:peek() - size.h) >= 0.5 then
				room:set(size.h)
			end
		end,
		items = "center",
		justify = "center",
		on_file_hover = zone.on_file_hover,
		on_file_drop = zone.on_file_drop,
		drop_when = zone.drop_when,
		on_drag_over = zone.on_drag_over,
		on_drag_leave = zone.on_drag_leave,
		on_hover = zone.on_hover,
		on_drop = zone.on_drop,
		ui.show(function(): boolean
			return not route.needs_project:get()
		end, ui.slot("chat.home", { w_full = true, items = "center", gap = "$space.3", mb = "$space.8" })),
		ui.show(function(): boolean
			return not route.needs_project:get() and portrait() > 0
		end, ui.row {
			absolute = true,
			left = 0,
			right = 0,
			top = function(): number
				return ui.raw(room:get() / 2 - COMPOSER_RISE - portrait(), "above the composer, as it floats over the page's middle")
			end,
			justify = "center",
			pointer_events = "none",
			Nemo.Portrait { id = "nemo-portrait", size = portrait, large = true },
		}),
		ui.show(function(): boolean
			return route.needs_project:get()
		end, ui.div { mt = ui.raw(-38, "half the title strip up: centred on the window, as the eye reads it"), first_project() }),
	}
end

return Home
