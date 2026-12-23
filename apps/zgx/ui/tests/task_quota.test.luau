-- A task whose subscription ran out: paused, and gone on with only the way the person chooses.

local BAR = "#task-quota"

local function open(command: string): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	app:set_state("fixture.chats", {
		a2 = { session = { id = "a2", state = "ready", title = "a2", running = false, queue = {}, todos = {}, tasks = {} } },
	})
	app:command(command)
	app:frames(10)
	app:click('#shell-sidebar >> role:button "Write the docs"')
	app:frames(30)
	return app
end

local function calls(app: any): string
	return app:state("calls") or ""
end

local function says(app: any, words: string): boolean
	return app:has(`{BAR} >> ~"{words}"`)
end

test("a task out of quota says so, when it is back, and what else could go on", function()
	local app = open("fixture.quota_out")
	expect(says(app, "Codex is out of quota")).to_be(true)
	expect(says(app, "Nothing is lost. Its quota is back at")).to_be(true)
	expect(app:has('#shell-sidebar >> ~"Out of quota"')).to_be(true)
	expect(app:has('#task-outcome >> "Not finished, but you can already decide."')).to_be(true)
	expect(calls(app)).never.to_contain("continue:")
	app:click(`{BAR} >> role:button "Continue with Claude Code (62% left)"`)
	app:frames(20)
	expect(calls(app)).to_contain("continue:a2:now:claude-code")
	expect(app:has(BAR)).to_be(false)
	expect(app:error()).to_be_nil()
end)

test("waiting is chosen, said, and can be given up", function()
	local app = open("fixture.quota_out")
	app:click("#quota-wait")
	app:frames(20)
	expect(calls(app)).to_contain("continue:a2:later:")
	expect(says(app, "It goes on by itself at")).to_be(true)
	expect(app:has("#quota-wait")).to_be(false)
	app:click("#quota-no-wait")
	app:frames(20)
	expect(calls(app)).to_contain("continue:a2:never:")
	expect(app:has("#quota-wait")).to_be(true)
end)

test("what isn't known is said to be, and there is no wait to offer", function()
	local app = open("fixture.quota_unknown")
	expect(says(app, "Helm doesn't know when its quota is back.")).to_be(true)
	expect(says(app, "Continue with Claude Code (quota unknown)")).to_be(true)
	expect(app:has("#quota-wait")).to_be(false)
	app:click("#quota-again")
	app:frames(20)
	expect(calls(app)).to_contain("continue:a2:now:")
end)
