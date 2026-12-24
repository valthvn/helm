-- Nemo, the captain: a grey drawing of each face (tools/nemo_portrait.py), and the sea over it as rows of white waves, each as thick as the drawing is light there. Waves are drawn at the size shown, so they are sharp at any; they stand still, and cost nothing, unless Nemo is doing something.

local motion = require("@self/motion")
local locale = require("@self/locale")

local M = {}

export type Mood = "idle" | "listening" | "thinking" | "speaking"
export type Props = { size: number | () -> number, large: boolean?, id: string?, mood: (() -> Mood)?, decorative: boolean? }

local FACES = 5
local FACE: { [Mood]: number } = { idle = 0, listening = 1, thinking = 2, speaking = 4 }
-- The mouth while speaking: open, half, shut, half..., uneven as speech is.
local SAYS = { 3, 4, 3, 0, 4, 3, 4, 0, 3, 0 }
local SAY_MS = 130

-- Waves from top to bottom, their height and length on a drawing 96 wide.
local SMALL, LARGE = { 26, 0.6, 12 }, { 38, 0.55, 11 }
-- How fast the waves run, how much higher they get, and how often they swell.
local SEA: { [Mood]: { number } } = {
	idle = { 0, 0, 0 },
	listening = { 1.2, 0.9, 2.2 },
	thinking = { 3.4, 0.35, 0 },
	speaking = { 5, 1.1, 7 },
}

local WAVES = ui.layer_shader([[
fn nemo_light(at:vec2<f32>,pitch:f32,unit:f32)->f32 {
 var sum=0.;
 for(var i=0;i<6;i++) {
  let d=vec2(select(-.4,.4,i>2),(f32(i%3)-1.)*.35*pitch);
  sum+=zgx_sample(clamp(at+d,vec2(.2),vec2(95.8))*unit).r;
 }
 return sum/6.;
}
fn layer(input:LayerInput)->vec4<f32> {
 let count=input.params[0].x; let sea=input.params[1];
 let unit=max(input.size.x,1.)/96.;
 let q=input.p/unit;
 let pitch=96./count;
 let swell=1.+sea.y*(.5-.5*cos(input.time*sea.z))+select(0.,sea.y,sea.z==0.);
 let height=input.params[0].y*swell;
 let near=floor(q.y/pitch);
 var ink=0.;
 for(var i=-1;i<2;i++) {
  let row=near+f32(i);
  let y=(row+.5)*pitch+height*sin(6.2831853*q.x/input.params[0].z+row*.9-input.time*sea.x);
  let v=nemo_light(vec2(q.x,y),pitch,unit);
  let half=select(0.,pitch*(.04+.92*pow(v,1.05))*.5,v>.03);
  ink=max(ink,clamp((half-abs(q.y-y))*unit*input.scale+.5,0.,1.)*select(0.,1.,v>.03));
 }
 return vec4(mix(vec3(.039,.051,.059),vec3(.949,.957,.953),ink),input.color.a);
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
	local waves = if props.large then LARGE else SMALL
	-- The clock is fixed when a node is made: running or not are two nodes.
	local function water(running: boolean): Node
		return ui.div {
			absolute = true,
			left = 0,
			top = 0,
			w = props.size,
			h = props.size,
			overflow = "hidden",
			layer_shader = WAVES,
			layer_clock = running,
			layer_params = function(): any
				local sea = SEA[if motion.reduced() then "idle" else mood()]
				return { { waves[1], waves[2], waves[3], 0 }, { sea[1], sea[2], sea[3], 0 }, { 0, 0, 0, 0 }, { 0, 0, 0, 0 } }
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
		overflow = "hidden",
		rounded = "$radius.full",
		border = 2,
		-- A bright ring says "go on, I hear you", told from the other moods at any size.
		border_color = function(): string
			return if mood() == "listening" then "$text.primary" else "$border"
		end,
		on_visible = function(visible: boolean)
			seen:set(visible)
		end,
		ui.show(moves, function(): Node
			return water(true)
		end, function(): Node
			return water(false)
		end),
	}
end)

return M
