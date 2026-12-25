-- A Bot's face, drawn in dots the way Nemo is: a silhouette, eyes and a mouth from a short key.
-- Known keys are hand-made; an unknown key hashes to a stable face of its own.

local motion = require("@self/motion")
local locale = require("@self/locale")

local M = {}

local KNOWN = {
	veille = { 0, 0, 0 },
	relecture = { 1, 1, 1 },
	courrier = { 2, 2, 2 },
	atelier = { 3, 1, 1 },
	guet = { 4, 2, 2 },
	chronique = { 5, 0, 1 },
	sentinelle = { 6, 1, 0 },
	messager = { 7, 2, 3 },
}

M.KEYS = { "veille", "relecture", "courrier", "atelier", "guet", "chronique", "sentinelle", "messager" }
M.DEFAULT = "veille"

local DOTS = ui.shader([[
fn zr_inside(q:vec2<f32>, shape:f32)->f32 {
 var yes=false;
 if shape<.5 {
  yes=length(q)<.92;
 } else if shape<1.5 {
  let head=abs(q.x)<.86 && q.y>-.62 && q.y<.8;
  let antenna=q.y<-.78 && abs(q.x)<.09;
  yes=head || antenna;
 } else if shape<2.5 {
  let notch=q.y<-.35 && abs(abs(q.x)-.6)>.24-(-.35-q.y)*.35;
  let head=length(vec2(q.x*.95,(q.y-.18)*1.2))>.88;
  yes=!notch && !head;
 } else if shape<3.5 {
  yes=abs(q.x)*.98+abs(q.y)<1.02;
 } else if shape<4.5 {
  yes=length(vec2(q.x*1.18,q.y*.78))<.94;
 } else if shape<5.5 {
  yes=abs(q.y)<.87 && abs(q.x)<.94 && (abs(q.x)<.52 || abs(q.y)<.87-(abs(q.x)-.52)*1.35);
 } else if shape<6.5 {
  let top=length(vec2(q.x*1.28,q.y+.2))<.72;
  let bottom=length(vec2(q.x*.98,q.y-.24))<.7;
  yes=top || bottom;
 } else {
  yes=q.y>-.88 && q.y<.88 && abs(q.x)<.86-max(q.y,0.)*.48;
 }
 return select(0.,1.,yes);
}
fn zr_shade(q:vec2<f32>, shape:f32)->f32 {
 var v=clamp(.95-.35*min(length(q),1.),.55,1.);
 if shape<.5 {
  v=.55+.45*(1.-min(length(q),.92));
 } else if shape<1.5 {
  v=clamp(.8-.25*q.y,.55,1.);
 } else if shape<2.5 {
  v=clamp(.6+.35*q.x,.25,1.);
 }
 return v;
}
fn zr_eye(q:vec2<f32>, kind:f32)->f32 {
 var cut=false;
 if kind<.5 {
  cut=length(vec2(abs(q.x)-.36,q.y+.12))<.2;
 } else if kind<1.5 {
  let band=q.y>-.32 && q.y<.06 && abs(q.x)<.64;
  let bar=abs(abs(q.x)-.34)<.12;
  cut=band && !bar;
 } else if kind<2.5 {
  cut=abs(abs(q.x)-.36)<.16 && abs(q.y-.05)<.09;
 } else {
  cut=length(vec2(q.x,q.y+.12))<.21;
 }
 return select(0.,1.,cut);
}
fn zr_mouth(q:vec2<f32>, kind:f32)->f32 {
 var cut=false;
 if kind<.5 {
  cut=abs(q.y-.45)<.07 && abs(q.x)<.25;
 } else if kind<1.5 {
  cut=abs(q.y-.45)<.07 && abs(q.x)<.42;
 } else if kind<2.5 {
  cut=length(vec2(q.x,(q.y-.45)*1.4))<.12;
 } else {
  cut=abs(q.y-(.58-q.x*q.x*1.3))<.07 && abs(q.x)<.33;
 }
 return select(0.,1.,cut);
}
fn fill(input:FillInput)->vec4<f32> {
 let ink=input.params[0];
 let shape=input.params[1].x;
 let eyes=input.params[1].y;
 let mouth=input.params[1].z;
 let working=input.params[1].w;
 let side=min(input.size.x,input.size.y);
 let dots=select(11.,select(15.,select(19.,33.,side>64.),side>40.),side>24.);
 let pitch=side/dots;
 let cell=floor(input.p/pitch);
 let centre=(cell+.5)*pitch;
 let q=(centre/side)*2.-1.;
 let inside=zr_inside(q,shape);
 let cut=max(zr_eye(q,eyes),zr_mouth(q,mouth));
 let v=zr_shade(q,shape);
 let breathe=.5+.5*sin(input.time*2.8+q.y*2.4+q.x*.8);
 let radius=pitch*(.24+.24*v+.035*working*breathe);
 let near=length(input.p-centre)-radius;
 let dot=clamp(.5-near*input.scale,0.,1.);
 let shade=clamp(.45+.6*v,0.,1.);
 return vec4(ink.rgb,ink.a*dot*inside*(1.-cut)*shade);
}
]])

local function hash(text: string): number
	local h = 2166136261
	for i = 1, #text do
		h = bit32.bxor(h, string.byte(text, i))
		h = (bit32.lshift(h, 5) + h * 167) % 4294967296
	end
	h = bit32.bxor(h, bit32.rshift(h, 16))
	return h
end

function M.parts(face: string): (number, number, number)
	local known = KNOWN[face]
	if known then
		return known[1], known[2], known[3]
	end
	local h = hash(face)
	return h % 8, math.floor(h / 8) % 4, math.floor(h / 32) % 4
end

export type Props = {
	face: string,
	size: number,
	working: (boolean | (() -> boolean))?,
	id: string?,
	label: string?,
	decorative: boolean?,
}

M.Component = ui.component(function(props: Props): Node
	local function is_working(): boolean
		local value = props.working
		if type(value) == "function" then
			return (value :: () -> boolean)()
		end
		return value == true
	end
	local function moves(): boolean
		return is_working() and not motion.reduced()
	end
	local function name(): string
		if props.label then
			return props.label
		end
		if KNOWN[props.face] then
			return locale.s(`bots.face.{props.face}`)
		end
		return props.face
	end
	local shape, eyes, mouth = M.parts(props.face)
	local function drawing(running: boolean): Node
		return ui.div {
			w = props.size,
			h = props.size,
			shrink = 0,
			relative = true,
			bg_shader = DOTS,
			shader_clock = running,
			shader_params = {
				"$text.primary",
				{ shape, eyes, mouth, if running then 1 else 0 },
				{ 0, 0, 0, 0 },
				{ 0, 0, 0, 0 },
			},
		}
	end
	return ui.div {
		id = props.id,
		role = if props.decorative then nil else "img",
		aria_hidden = props.decorative,
		label = if props.decorative then nil else name,
		w = props.size,
		h = props.size,
		shrink = 0,
		relative = true,
		ui.show(moves, drawing(true), drawing(false)),
	}
end)

return M
