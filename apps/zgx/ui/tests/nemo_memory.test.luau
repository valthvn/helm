-- What Nemo remembers, which the person opens and deletes.

local LIST = "#nemo-memory"

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	app:click("#nemo-card")
	app:frames(40)
	app:click("#nemo-memory-open")
	app:frames(30)
	return app
end

test("each memory is listed, and opens in the person's editor", function()
	local app = open()
	expect(app:has(`{LIST} >> "Your preferences"`)).to_be(true)
	expect(app:has(`{LIST} >> "3 lines"`)).to_be(true)
	expect(app:has(`{LIST} >> "1 line"`)).to_be(true)
	app:click(`{LIST} >> role:button "Open shop"`)
	app:frames(10)
	expect(app:state("calls")).to_contain("nemo:memory:open:p1")
	expect(app:error()).to_be_nil()
end)

test("a memory is deleted only once the person confirms", function()
	local app = open()
	app:click(`{LIST} >> role:button "Delete Your preferences"`)
	app:frames(10)
	expect(app:has(`{LIST} >> "Delete this memory for good?"`)).to_be(true)
	expect(app:state("calls") or "").never.to_contain("memory:delete")
	app:click(`{LIST} >> role:button "Cancel Your preferences"`)
	app:frames(10)
	expect(app:has(`{LIST} >> "3 lines"`)).to_be(true)
	for _, name in { "Your preferences", "shop" } do
		app:click(`{LIST} >> role:button "Delete {name}"`)
		app:frames(10)
		app:click(`{LIST} >> role:button "Delete {name}"`)
		app:frames(20)
	end
	expect(app:state("calls")).to_contain("nemo:memory:delete:preferences")
	expect(app:state("calls")).to_contain("nemo:memory:delete:p1")
	expect(app:has(`{LIST} >> ~"Nothing yet."`)).to_be(true)
	expect(app:error()).to_be_nil()
end)
