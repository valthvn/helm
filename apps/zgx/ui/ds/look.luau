local material = require("@self/material")
local locale = require("@self/locale")
local palettes = require("@self/palettes")

local M = {}

export type Accent = { value: string, label: string, preset: boolean?, own: boolean? }

local function accent(value: string, preset: boolean?): Accent
	return setmetatable({ value = value, preset = preset }, {
		__index = function(_, field: string): string?
			if field == "label" then
				return locale.s(`ds.look.accent.{if value == "zeron" then "violet" else value}`)
			end
			return nil
		end,
	}) :: any
end

M.ACCENTS = {
	accent("default"),
	accent("red", true),
	accent("orange", true),
	accent("amber", true),
	accent("yellow", true),
	accent("lime", true),
	accent("green", true),
	accent("teal", true),
	accent("cyan", true),
	accent("blue", true),
	accent("indigo", true),
	accent("zeron", true),
	accent("fuchsia", true),
	accent("pink", true),
} :: { Accent }

-- A preset's name, or a colour of the person's own as "#rrggbb".
M.accent = ui.persist("accent", "default")
M.own = ui.persist("accent_own", "#e0a83c")

-- "#rrggbb" of what was typed, with or without its #, three digits or six; nil for anything else.
function M.hex(text: string): string?
	local digits = string.lower(string.match(text, "^%s*#?(%x+)%s*$") or "")
	if #digits == 3 then
		digits = string.gsub(digits, "%x", "%0%0")
	end
	return if #digits == 6 then `#{digits}` else nil
end

-- A colour of one's own is worn as near to itself as can still be read on the window.
function M.fitted(hex: string): string
	local window = ui.theme.get("zeron.window")
	return if type(window) == "string" then palettes.ensure(hex, { window }, 4.5) else hex
end

function M.hue(hex: string): number
	local r, g, b = tonumber(string.sub(hex, 2, 3), 16) or 0, tonumber(string.sub(hex, 4, 5), 16) or 0, tonumber(string.sub(hex, 6, 7), 16) or 0
	local most, least = math.max(r, g, b), math.min(r, g, b)
	local d = most - least
	if d == 0 then
		return 0
	end
	local h = if most == r then ((g - b) / d) % 6 elseif most == g then (b - r) / d + 2 else (r - g) / d + 4
	return math.floor(h * 60 + 0.5) % 360
end

-- One hue at a strength that stays pleasant under text and beside it.
function M.of_hue(hue: number): string
	local function channel(n: number): string
		local k = (n + hue / 30) % 12
		local v = 0.58 - 0.3 * math.max(-1, math.min(k - 3, 9 - k, 1))
		return string.format("%02x", math.floor(v * 255 + 0.5))
	end
	return `#{channel(0)}{channel(8)}{channel(4)}`
end

function M.find(value: string): Accent
	local own = M.hex(value)
	if own then
		return { value = own, label = locale.s("ds.look.accent.own"), preset = true, own = true }
	end
	for _, a in M.ACCENTS do
		if a.value == value then
			return a
		end
	end
	return M.ACCENTS[1]
end

function M.ink(a: Accent): string
	return if a.own then M.fitted(a.value) else `$zeron.accents.{a.value}`
end

function M.theme(value: string?): { [string]: any }?
	local a = M.find(value or M.accent:get())
	if not a.preset then
		return nil
	end
	if a.own then
		local ink = M.fitted(a.value)
		return { accent = ink, ["accent.hover"] = palettes.mix(ink, palettes.on(ink), 0.12), ["accent.text"] = palettes.on(ink) }
	end
	return { accent = `$zeron.accents.{a.value}` }
end

M.TEXT_SIZES = { 12, 13, 14, 15, 16 }
M.text_size = ui.persist("text_size", 13)

local SIZED = {
	"font.size.xs", "font.size.sm", "font.size.md", "font.size.lg", "font.size.xl", "font.size.xxl",
	"font.line.xs", "font.line.sm", "font.line.md", "font.line.lg", "font.line.xl", "font.line.xxl",
	"zeron.prose.size", "zeron.prose.line",
	"zeron.prose.h1.size", "zeron.prose.h1.line",
	"zeron.prose.h2.size", "zeron.prose.h2.line",
	"zeron.prose.h3.size", "zeron.prose.h3.line",
	"zeron.prose.small.size", "zeron.prose.small.line",
}

function M.text_theme(size: number?): { [string]: any }?
	local body = size or M.text_size:get()
	local base = (ui.theme.get("font.size.md") :: number?) or 13
	if body == base then
		return nil
	end
	local scale = body / base
	local out: { [string]: any } = {}
	for _, token in SIZED do
		local v = ui.theme.get(token) :: number?
		if type(v) == "number" then
			local line = string.find(token, "line", 1, true) ~= nil
			out[token] = if line then math.floor(v * scale + 0.5) else math.floor(v * scale * 2 + 0.5) / 2
		end
	end
	return out
end

M.interface_font = ui.persist("interface_font", "")
M.code_font = ui.persist("code_font", "")

function M.font_theme(interface: string?, code: string?): { [string]: any }?
	local sans = interface or M.interface_font:get()
	local mono = code or M.code_font:get()
	if sans == "" and mono == "" then
		return nil
	end
	local out: { [string]: any } = {}
	if sans ~= "" then
		out["font.sans"] = `"{sans}"`
	end
	if mono ~= "" then
		out["font.mono"] = `"{mono}"`
	end
	return out
end

function M.code_family(): string
	local chosen = M.code_font:get()
	if chosen ~= "" then
		return chosen
	end
	local own = ui.theme.get("font.mono")
	return if type(own) == "string" and own ~= "" then own else "mono"
end

M.accented = ui.persist("accent_throughout", true)

function M.accented_theme(on: boolean?): { [string]: any }?
	if on == nil then
		on = M.accented:get()
	end
	if not on then
		return nil
	end
	return {
		["zeron.status.working"] = "$zeron.accented.ink",
		["zeron.status.dot.working"] = "$zeron.accented.ink",
		["zeron.editor.match"] = "$zeron.accented.find",
		["zeron.editor.match_current"] = "$zeron.accented.find_current",
		["zeron.composer.token.file"] = "$zeron.accented.ink",
		["zeron.prose.marker"] = "$zeron.accented.ink",
		["zeron.prose.quote_rail"] = "$zeron.accented.rail",
		["zeron.prose.code_wash"] = "$zeron.accented.code_wash",
	}
end

function M.accented_ink(own: any): () -> any
	return function(): any
		if M.accented:get() then
			return "$zeron.accented.ink"
		end
		return if type(own) == "function" then own() else own
	end
end

function M.window_theme(): { [string]: any }?
	local out: { [string]: any }? = nil
	for _, part in { M.text_theme(), M.font_theme(), M.theme(), M.accented_theme() } do
		if part then
			out = out or {}
			for k, v in part do
				(out :: any)[k] = v
			end
		end
	end
	local glass = material.glass_theme()
	if glass then
		out = out or {}
		for k, v in glass do
			(out :: any)[k] = v
		end
	end
	local solid = material.solid_theme()
	if solid then
		out = out or {}
		for k, v in solid do
			(out :: any)[k] = v
		end
	end
	return out
end

return M
