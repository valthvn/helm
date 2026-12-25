local PAGE = "#settings-page"
local OLD_ACCENT = "ds/look.luau::accent"
local OLD_OWN = "ds/look.luau::accent_own"
local OLD_THROUGHOUT = "ds/look.luau::accent_throughout"

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(30)
	app:command("fixture.dark")
	app:frames(5)
	return app
end

local function theme(app: any): { [string]: any }
	app:command("settings_stub.read_theme")
	app:frames(2)
	return app:state("settings_stub_window_theme")
end

local function expect_accented(t: { [string]: any })
	expect(t.accent).to_be_nil()
	expect(t.accented_ink).to_be(t.accent_ink)
	for _, key in { "link", "working", "working_dot", "file_token", "marker" } do
		expect(t[key]).to_be("$zeron.accented.ink")
	end
	expect(t.find).to_be("$zeron.accented.find")
	expect(t.find_current).to_be("$zeron.accented.find_current")
	expect(t.quote_rail).to_be("$zeron.accented.rail")
	expect(t.code_wash).to_be("$zeron.accented.code_wash")
end

test("Appearance shows no accent radio, custom colour or throughout switch", function()
	local app = open()
	app:command("shell.settings")
	app:frames(30)
	app:click('#shell-settings >> role:tab "Appearance"')
	app:frames(30)
	expect(app:has(`{PAGE} >> role:radiogroup "Mode"`)).to_be(true)
	expect(app:has(`{PAGE} >> role:radiogroup "Accent"`)).to_be(false)
	expect(app:has(`{PAGE} >> role:radio "Orange"`)).to_be(false)
	expect(app:has("#accent-own")).to_be(false)
	expect(app:has(`{PAGE} >> role:textbox "Color as #RRGGBB"`)).to_be(false)
	expect(app:has(`{PAGE} >> role:switch "Accent color throughout"`)).to_be(false)
	expect(app:error()).to_be_nil()
end)

test("the window always uses the accented tokens and each theme's own accent", function()
	local app = open()
	local dark = theme(app)
	expect(dark.accent_ink).to_be("#ffffffff")
	expect_accented(dark)
	app:command("fixture.light")
	app:frames(5)
	local light = theme(app)
	expect(light.accent_ink).to_be("#1b1b1dff")
	expect_accented(light)
	expect(app:error()).to_be_nil()
end)

test("saved old accent and throughout=false change nothing", function()
	local old = mount("tests/legacy/shell_fixture.luau")
	old:frames(5)
	expect(old:state(OLD_ACCENT)).to_be("orange")
	expect(old:state(OLD_OWN)).to_be("#101040")
	expect(old:state(OLD_THROUGHOUT)).to_be(false)
	local app = open()
	app:frames(5)
	local t = theme(app)
	expect(t.accent_ink).to_be("#ffffffff")
	expect_accented(t)
	expect(app:error()).to_be_nil()
end)

test("a conversation with links, lists, quotes and inline code draws", function()
	local app = mount("chat_fixture.luau")
	app:resize(900, 700)
	app:command("go_s2")
	app:frames(30)
	app:type("role:textbox", "See [the docs](https://example.com), `code`:\n\n- one\n- two\n\n1. first\n\n> quoted")
	app:key("Enter")
	app:frames(30)
	expect(app:wait('~"quoted"', { timeout_ms = 2000 })).to_be(true)
	expect(app:error()).to_be_nil()
end)
