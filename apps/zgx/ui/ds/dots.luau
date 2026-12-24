-- Shade drawn in dots, the way Nemo is: a 4x4 pattern of dots, thicker toward one side. It lies beside words, never behind them.

local M = {}

-- `from`: where the shade is thickest, across and down (0 to 1). `reach`: how far it goes, in the box's widths and heights.
export type Props = { from: { number }, reach: { number }, pitch: number?, ink: string?, [string]: any }

local SHADE = ui.shader([[
fn dots_step(c:vec2<f32>)->f32 {
 var steps=array<f32,16>(0.,8.,2.,10.,12.,4.,14.,6.,3.,11.,1.,9.,15.,7.,13.,5.);
 return (steps[u32(c.y)%4u*4u+u32(c.x)%4u]+.5)/16.;
}
fn fill(input:FillInput)->vec4<f32> {
 let ink=input.params[0]; let place=input.params[1]; let pitch=input.params[2].x;
 let cell=floor(input.p/pitch);
 let away=abs((cell+.5)*pitch/input.size-place.xy)/place.zw;
 let shade=1.-length(away);
 let near=length(input.p-(cell+.5)*pitch)-pitch*.2;
 return vec4(ink.rgb,ink.a*select(0.,clamp(.5-near*input.scale,0.,1.),shade>dots_step(cell)));
}
]])

function M.Dots(props: Props): Node
	local box: { [string]: any } = { pointer_events = "none", aria_hidden = true }
	for k, v in props do
		if k ~= "from" and k ~= "reach" and k ~= "pitch" and k ~= "ink" then
			box[k] = v
		end
	end
	box.bg_shader = SHADE
	box.shader_params = {
		props.ink or "$text.primary",
		{ props.from[1], props.from[2], props.reach[1], props.reach[2] },
		{ props.pitch or 4, 0, 0, 0 },
		{ 0, 0, 0, 0 },
	}
	return ui.div(box)
end

return M
