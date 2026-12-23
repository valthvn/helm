local ds = require("@ds")
local Onboarding = ds.Onboarding
local state = require("@self/state")
local actions = require("@self/actions")
local welcome = require("@self/welcome")
local appearance = require("@self/appearance")
local providers = require("@self/providers")
local done = require("@self/done")

local NAV = { on_back = actions.back, on_continue = actions.next }

local arrived = ui.shared("onboarding.arrived", true)

local STEPS: { [state.Step]: () -> Node } = {
	welcome = function()
		return welcome.screen { on_start = actions.next }
	end,
	appearance = function()
		return appearance(NAV)
	end,
	providers = function()
		return providers(NAV :: any)
	end,
	done = function()
		return done(NAV)
	end,
}

return function(): Node
	ui.effect(function()
		actions.apply_scheme(state.appearance:get())
	end)
	return Onboarding.Frame {
		opaque = function()
			return not arrived:get()
		end,
		steps = {
			count = function(): number
				local _, count = state.position(state.step:get())
				return count
			end,
			current = function(): number?
				local n = state.position(state.step:get())
				return n
			end,
		},
		ui.presence(state.step, function(s: state.Step)
			local build = STEPS[s] or STEPS.welcome
			return build()
		end, {
			w_full = true,
			h_full = true,
			mode = "wait",
			enter = { opacity = { 0, 1 }, y = { 12, 0 }, blur = { 8, 0 }, duration = 420, ease = "outExpo" },
			exit = { opacity = 0, y = -8, duration = 160, ease = "inQuad" },
		}),
	}
end
