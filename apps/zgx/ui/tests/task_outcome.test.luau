-- A finished task's work: kept, changed or thrown away from the bar over its conversation.

local BAR = "#task-outcome"

local function open(title: string?, answer: string?): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	local ready = {}
	for _, id in { "a1", "a2", "a3" } do
		ready[id] = { session = { id = id, state = "ready", title = id, running = false, queue = {}, todos = {}, tasks = {} } }
	end
	app:set_state("fixture.chats", ready)
	if answer then
		app:command(`fixture.keep_{answer}`)
	end
	app:click(`#shell-sidebar >> role:button "{title or "Write the docs"}"`)
	app:frames(30)
	return app
end

local function calls(app: any): string
	return app:state("calls") or ""
end

local function says(app: any, where: string, words: string): boolean
	return app:has(`{where} >> ~"{words}"`)
end

test("a finished task with work of its own offers what to do with it", function()
	local app = open()
	expect(says(app, BAR, "Try the result, then decide.")).to_be(true)
	expect(says(app, BAR, "3 files changed (+42 −7), apart from your project.")).to_be(true)
	for _, id in { "#task-keep", "#task-change", "#task-discard" } do
		expect(app:has(id)).to_be(true)
	end
	expect(app:has("#task-merge")).to_be(false)
	expect(app:error()).to_be_nil()
end)

test("a task still working, or one with nothing of its own, offers nothing", function()
	expect(open("Fix the build"):has(BAR)).to_be(false)
	expect(open("Tidy the tests"):has(BAR)).to_be(false)
end)

test("Keep brings the work into the project and says where", function()
	local app = open()
	app:click("#task-keep")
	app:frames(30)
	expect(calls(app)).to_contain("keep:a2")
	expect(app:has(BAR)).to_be(false)
	expect(app:has('"Kept in main"')).to_be(true)
end)

test("a conflict says which files, touches nothing, and hands the task the words to sort it out", function()
	local app = open(nil, "conflict")
	app:click("#task-keep")
	app:frames(30)
	expect(says(app, BAR, "main and this task changed the same lines.")).to_be(true)
	expect(says(app, BAR, "src/app.rs, README.md, a.txt and 1 more")).to_be(true)
	expect(app:text("#task-keep")).to_be("Keep again")
	app:click("#task-merge")
	app:frames(10)
	expect(app:state("chat.composer.text")).to_contain("Merge the branch main into yours")
	app:command("fixture.keep_kept")
	app:click("#task-keep")
	app:frames(30)
	expect(app:has(BAR)).to_be(false)
end)

test("the person's own uncommitted work, or an error, is said in the bar", function()
	local app = open(nil, "blocked")
	app:click("#task-keep")
	app:frames(30)
	expect(says(app, BAR, "You have uncommitted work in the same files.")).to_be(true)
	expect(app:has("#task-merge")).to_be(false)
	app:command("fixture.keep_failed")
	app:click("#task-keep")
	app:frames(30)
	expect(says(app, BAR, "That didn't work. Nothing was lost.")).to_be(true)
	expect(says(app, BAR, "The disk is full.")).to_be(true)
end)

test("Change puts the person in the message field", function()
	local app = open()
	local before = app:state("chat_focus") or 0
	app:click("#task-change")
	app:frames(5)
	expect(app:state("chat_focus") > before).to_be(true)
	expect(calls(app)).never.to_contain("keep:")
end)

test("Discard asks first, and then leaves the task", function()
	local app = open()
	app:click("#task-discard")
	app:frames(30)
	expect(says(app, "role:dialog", "What it changed is deleted for good.")).to_be(true)
	app:click('role:dialog >> role:button "Cancel"')
	app:frames(30)
	expect(calls(app)).never.to_contain("discard:")
	app:click("#task-discard")
	app:frames(30)
	app:click('role:dialog >> role:button "Discard"')
	app:frames(30)
	expect(calls(app)).to_contain("discard:a2")
	expect(app:has(BAR)).to_be(false)
	expect(app:error()).to_be_nil()
end)
