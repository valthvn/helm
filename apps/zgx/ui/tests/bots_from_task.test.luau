-- A task's menu can turn it into a Bot, prefilled from the task and its first request, without
-- creating anything or changing the task until the person confirms.

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1226, 752)
	app:frames(30)
	return app
end

test("Make a Bot opens the form with the task's project, agent, model and first request", function()
	local app = open()
	app:right_click('#shell-sidebar >> role:button "Fix the build"')
	app:frames(20)
	expect(app:has('role:menuitem "Make a Bot"')).to_be(true)
	app:click('role:menuitem "Make a Bot"')
	app:frames(45)
	expect(app:has('role:dialog "New Bot"')).to_be(true)
	local form = app:tree("#bot-form")
	expect(form:find("Fix the build", 1, true) ~= nil).to_be(true)
	expect(form:find("Fix the build and keep the checkout tidy.", 1, true) ~= nil).to_be(true)
	expect(form:find("Atlas", 1, true) ~= nil).to_be(true)
	expect(form:find("Claude", 1, true) ~= nil).to_be(true)
	expect(form:find("Opus", 1, true) ~= nil).to_be(true)
	expect(app:state("calls")).never.to_contain("bots:create")
	expect(app:has('#shell-sidebar >> role:button "Fix the build" >> "Claude · Working"')).to_be(true)

	app:click('role:dialog "New Bot" >> role:button "Create"')
	app:frames(55)
	expect(app:state("calls")).to_contain("bots:create:Fix the build:veille:atlas:claude-code:opus")
	expect(app:has('#shell-sidebar >> role:button "Fix the build" >> "Claude · Working"')).to_be(true)
	expect(app:state("shell_route_path")).to_be("/session/bot-b11")
	expect(app:error()).to_be_nil()
end)
