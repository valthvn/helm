local function settle(app: any)
	app:frames(30)
end

local function box(app: any, target: string): (number, number, number, number)
	local line = app:tree(target):match("[^\n]+") or ""
	local x, y, w, h = line:match("(%-?[%d%.]+),(%-?[%d%.]+) ([%d%.]+)x([%d%.]+)")
	return tonumber(x) or -1, tonumber(y) or -1, tonumber(w) or -1, tonumber(h) or -1
end
local function height(app: any): number
	local _, _, _, h = box(app, "role:dialog")
	return h
end
local function alpha(app: any): { panel: number }
	return app:state("test_picker_alpha") :: any
end
local function watch(app: any)
	app:set_state("test_picker_alpha", { panel = 1 })
end
local function listed(app: any): boolean
	for line in app:tree():gmatch("[^\n]+") do
		if line:find(" dialog ", 1, true) and not line:find(" hidden", 1, true) then
			return true
		end
	end
	return false
end

local function opened(app: any)
	app:resize(600, 700)
	settle(app)
	watch(app)
	app:click('role:button "Model"')
	settle(app)
end

test("the panel opens whole and solid, and Escape closes it", function()
	local app = mount("picker_fixture.luau")
	opened(app)
	local h = height(app)
	expect(alpha(app).panel).to_be(1)
	expect(app:has('role:option ~"Sonnet"')).to_be(true)
	expect(app:has('role:option ~"Opus"')).to_be(true)
	app:click('role:option ~"Opus"')
	settle(app)
	expect(height(app)).to_be(h)
	expect(app:state("test_picker_model")).to_be("opus")
	app:key("Escape")
	settle(app)
	expect(listed(app)).to_be(false)
end)

test("the panel stays solid as its trigger moves", function()
	local app = mount("picker_fixture.luau")
	opened(app)
	watch(app)
	local _, y0 = box(app, "role:dialog")
	app:set_state("test_picker_above", 80)
	settle(app)
	local _, y1 = box(app, "role:dialog")
	expect(y1 - y0).to_be(80)
	app:set_state("test_picker_above", 0)
	settle(app)
	expect(alpha(app).panel).to_be(1)
end)

test("the agents are stepped through from the keyboard, and Escape closes the panel from anywhere in it", function()
	local app = mount("picker_fixture.luau")
	opened(app)
	app:key("ArrowRight")
	settle(app)
	expect(app:has('role:option ~"GPT"')).to_be(true)
	expect(app:has('role:option ~"Sonnet"')).to_be(false)
	app:key("Enter")
	settle(app)
	expect(app:state("test_picker_model")).to_be("gpt")
	app:key("ArrowLeft")
	settle(app)
	expect(app:has('role:option ~"Sonnet"')).to_be(true)
	for _, target in { 'role:radio "High"', 'role:tab "Codex"' } do
		app:click(target)
		settle(app)
		app:key("Escape")
		settle(app)
		expect(`{target}: open {listed(app)}`).to_be(`{target}: open false`)
		app:click('role:button "Model"')
		settle(app)
	end
end)

test("the chip of an open picker closes it", function()
	local app = mount("picker_fixture.luau")
	opened(app)
	app:click('role:button "Model"')
	settle(app)
	expect(listed(app)).to_be(false)
	app:click('role:button "Model"')
	settle(app)
	expect(listed(app)).to_be(true)
end)

test("a new chat's composer holds still under its open model picker", function()
	local app = mount("chat_fixture.luau")
	app:resize(960, 760)
	app:command("go_home")
	settle(app)
	local function chip_y(): number
		local _, y = box(app, '#chat-composer >> role:button "Model"')
		return y
	end
	local before = chip_y()
	app:click('#chat-composer >> role:button "Model"')
	settle(app)
	expect(listed(app)).to_be(true)
	local _, panel_y = box(app, "role:dialog")
	app:set_state("chat.composer.text", "one\ntwo\nthree\nfour")
	settle(app)
	expect(chip_y()).to_be(before)
	local _, panel_now = box(app, "role:dialog")
	expect(panel_now).to_be(panel_y)
	app:key("Escape")
	settle(app)
	expect(listed(app)).to_be(false)
	expect(chip_y() > before).to_be(true)
	app:set_state("chat.composer.text", "")
	settle(app)
end)
