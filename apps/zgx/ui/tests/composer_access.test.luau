local function menu(app: any): string
	app:frames(10)
	app:click('role:button "Access"')
	app:frames(20)
	return app:tree()
end

test("a mode the agent can't run in is listed with the reason, and a press doesn't take it", function()
	local app = mount("auto_access_fixture.luau")
	app:set_state("test_composer_access", "full")
	app:set_state("test_composer_offered", { full = true })
	local tree = menu(app)
	expect(tree).to_contain("This agent can't work this way")
	app:click('role:option ~"Supervised"')
	app:frames(20)
	expect(app:state("test_composer_access")).to_be("full")
end)
