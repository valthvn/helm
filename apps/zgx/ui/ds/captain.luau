-- Nemo, the captain: a grey drawing of each face (tools/nemo_portrait.py), shown as dots straight on the window. The dots are placed at the size shown, so they are sharp at any; they stand still, and cost nothing, unless Nemo is doing something.

local motion = require("@self/motion")
local locale = require("@self/locale")

local M = {}

export type Mood = "idle" | "listening" | "thinking" | "speaking"
export type Props = { size: number | () -> number, id: string?, mood: (() -> Mood)?, decorative: boolean? }

local FACES = 5
local FACE: { [Mood]: number } = { idle = 0, listening = 1, thinking = 2, speaking = 4 }
-- The mouth while speaking: open, half, shut, half..., uneven as speech is.
local SAYS = { 3, 4, 3, 0, 4, 3, 4, 0, 3, 0 }
local SAY_MS = 130

-- How the dots move: how much they swell and how fast, then how strong a light crosses the face and how fast.
local STIR: { [Mood]: { number } } = {
	idle = { 0, 0, 0, 0 },
	listening = { 0.45, 2.4, 0, 0 },
	thinking = { 0, 0, 0.9, 0.55 },
	speaking = { 0.2, 7, 0, 0 },
}

-- One dot a cell, lit where the drawing is lighter than the cell's step of a 4x4 pattern. On a light window the dots are the shadows instead, inside an outline, so the beard stays light.
local DOTS = ui.layer_shader([[
fn nemo_step(c:vec2<f32>)->f32 {
 var steps=array<f32,16>(0.,8.,2.,10.,12.,4.,14.,6.,3.,11.,1.,9.,15.,7.,13.,5.);
 return (steps[u32(c.y)%4u*4u+u32(c.x)%4u]+.8)/16.;
}
fn nemo_dot(input:LayerInput,at:vec2<f32>,pitch:f32)->f32 {
 let cell=floor(at/pitch);
 var light=0.; var there=0.;
 for(var i=0;i<4;i++) {
  let s=zgx_sample((cell+(vec2(f32(i%2),f32(i/2))+.5)/2.)*pitch/input.scale);
  light+=s.r*s.a/4.; there+=s.a/4.;
 }
 let stir=input.params[1];
 let across=(cell.x+cell.y*.6)*pitch/(input.size.x*input.scale)/1.6;
 let band=fract(input.time*stir.w)*1.6-.3;
 let more=1.+stir.x*(.5-.5*cos(input.time*stir.y))+stir.z*exp(-pow((across-band)/.13,2.));
 let step=nemo_step(cell);
 let lit=light*more>step;
 let shade=((1.-light)*.92+.02)*more>step && there>.5;
 let edge=there>.08 && there<.92;
 let on=select(lit,shade||edge,input.params[2].x>.5);
 let within=at-cell*pitch;
 return select(0.,1.,on && (pitch<=1. || max(within.x,within.y)<pitch*.82));
}
fn layer(input:LayerInput)->vec4<f32> {
 let pitch=max(input.size.x*input.scale/110.,1.);
 let at=input.p*input.scale;
 // Dots fall between pixels: each pixel shows how much of it they cover.
 var dot=0.;
 for(var i=0;i<9;i++) { dot+=nemo_dot(input,at+(vec2(f32(i%3),f32(i/3))-1.)/3.,pitch)/9.; }
 return vec4(input.params[0].rgb,input.params[0].a*dot);
}
]], { fps = 24 })

M.Captain = ui.component(function(props: Props): Node
	local function mood(): Mood
		return if props.mood then props.mood() else "idle"
	end
	local function side(): number
		return if type(props.size) == "function" then props.size() else props.size :: number
	end
	local said = ui.use_state(0)
	local seen = ui.use_state(false)
	local function moves(): boolean
		return seen:get() and mood() ~= "idle" and not motion.reduced()
	end
	ui.effect(function()
		if mood() ~= "speaking" or not moves() then
			said:set(0)
			return
		end
		ui.every(SAY_MS, function()
			said:set(said:peek() % #SAYS + 1)
		end)
	end)
	local function face(): number
		return SAYS[said:get()] or FACE[mood()]
	end
	-- The clock is fixed when a node is made: running or not are two nodes.
	local function drawing(running: boolean): Node
		return ui.div {
			absolute = true,
			left = 0,
			top = 0,
			w = props.size,
			h = props.size,
			overflow = "hidden",
			layer_shader = DOTS,
			layer_clock = running,
			layer_params = function(): any
				local kind = ui.theme.kind()
				local light = kind == "light" or kind == "high-contrast-light"
				return {
					ui.theme.get("text.primary"),
					STIR[if motion.reduced() then "idle" else mood()],
					{ if light then 1 else 0, 0, 0, 0 },
					{ 0, 0, 0, 0 },
				}
			end,
			ui.image {
				src = "assets/nemo/faces.png",
				absolute = true,
				top = 0,
				left = function(): number
					return -face() * side()
				end,
				w = function(): number
					return side() * FACES
				end,
				h = props.size,
				fit = "fill",
				aria_hidden = true,
			},
		}
	end
	return ui.div {
		id = props.id,
		role = if props.decorative then nil else "img",
		aria_hidden = props.decorative,
		label = if props.decorative
			then nil
			else function(): string
				return locale.s(`shell.nemo.portrait.{mood()}`)
			end,
		w = props.size,
		h = props.size,
		shrink = 0,
		relative = true,
		on_visible = function(visible: boolean)
			seen:set(visible)
		end,
		ui.show(moves, function(): Node
			return drawing(true)
		end, function(): Node
			return drawing(false)
		end),
	}
end)

return M
