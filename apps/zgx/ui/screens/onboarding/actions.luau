local state = require("./state")
local material = require("@ds/material")
local host = require("@app/screens/settings/host")
local setup = require("@app/screens/voice_setup")
local palettes = require("@ds/palettes")

local M = {}

local function move(by: number)
	local to = state.STEPS[(table.find(state.STEPS, state.step:peek()) or 1) + by]
	if to then
		state.step:set(to)
	end
end

function M.next()
	move(1)
end

function M.back()
	move(-1)
end

function M.apply_scheme(mode: state.Appearance)
	if mode == "system" then
		ui.theme.follow_system { dark = palettes.scheme.dark, light = palettes.scheme.light }
		ui.invoke("appearance", ui.null)
	else
		ui.theme.follow_system(false)
		ui.theme.current:set(if mode == "dark" then palettes.scheme.dark else palettes.scheme.light)
		ui.invoke("appearance", mode == "dark")
	end
end

function M.appearance(mode: state.Appearance)
	state.appearance:set(mode)
	M.apply_scheme(mode)
end

M.frosted = material.frosted

function M.finish()
	local phase = setup.phase:peek()
	local voice = phase == "ready" or phase == "downloading" or (phase == "failed" and setup.wanted:peek())
	host.invoke("app.open_main", if voice then "voice" else "text")
end

return M
