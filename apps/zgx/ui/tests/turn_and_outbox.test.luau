local Outbox = require("../screens/chat/outbox")
local TurnState = require("../screens/chat/turn_state")

local NOW = 1800000000

local function turn(fields: any): string?
	local t: any = { streaming = true, live = false, started = NOW - 120, now = NOW }
	for k, v in fields do
		t[k] = v
	end
	local said = TurnState.of(t)
	return if said then said.text else nil
end

test("a turn that's heard from keeps its working word", function()
	expect(turn({ live = true })).to_be(nil)
	expect(turn({ streaming = false })).to_be(nil)
end)

test("a reply its host stopped reporting reads as interrupted, not working", function()
	expect(turn({})).to_be("Interrupted")
	expect(turn({ started = NOW - 5 })).to_be(nil)
	expect(turn({ started = NOW - TurnState.GRACE - 1 })).to_be("Interrupted")
end)

test("a computer gone quiet is named", function()
	expect(turn({ host_unreachable = true, host = "Build box" })).to_be("Interrupted — can't reach Build box")
	expect(turn({ live = true, host_unreachable = true, host = "Build box" })).to_be("Interrupted — can't reach Build box")
end)

local function says(app: any, words: string): boolean
	return app:has(`#transcript >> ~"{words}"`)
end

test("on another computer gone quiet it's named", function()
	local app = mount("chat_fixture.luau")
	app:resize(960, 760)
	app:command("go_s2")
	app:frames(30)
	app:command("session_on_old")
	app:command("start_reply")
	app:frames(20)
	app:command("reply_stalls")
	app:frames(30)
	expect(says(app, "Interrupted — can't reach Old laptop")).to_be(true)
end)

test("on this computer, a turn that stopped reporting reads as interrupted", function()
	local app = mount("chat_fixture.luau")
	app:resize(960, 760)
	app:command("go_s2")
	app:frames(30)
	app:command("start_reply")
	app:frames(20)
	expect(says(app, "Interrupted")).to_be(false)
	app:command("reply_stalls")
	app:frames(30)
	expect(says(app, "Interrupted")).to_be(true)
end)

local function open_queue(app: any)
	if app:has('role:button "Open Queued"') then
		app:click('role:button "Open Queued"')
	else
		app:click('role:tab "Open Queued"')
	end
	app:wait("#never-shown", { timeout_ms = 320 })
	app:frames(10)
end

local function on_session(): any
	local app = mount("chat_fixture.luau")
	app:resize(960, 760)
	app:command("go_s2")
	app:frames(30)
	return app
end

test("the outbox's sends are queue rows, removable only where the engine can", function()
	local list = {
		{ id = "c1", text = "Already in the chat" },
		{ id = "o1", text = "Uploading", held = true },
		{ id = "o2", text = "Stopped", held = true, failure = "upload failed" },
	}
	expect(Outbox.has(list)).to_be(true)
	expect(Outbox.has({ list[1] })).to_be(false)
	local rows = Outbox.rows(list, true)
	expect(#rows).to_be(2)
	expect(rows[1].id).to_be("outbox:o1")
	expect(rows[1].waiting).to_be("Uploading…")
	expect(rows[2].waiting).to_be("Didn't send")
	expect(rows[2].removable).to_be(true)
	expect(Outbox.rows(list, false)[1].removable).to_be(false)
	expect(Outbox.id_of("outbox:o2")).to_be("o2")
	expect(Outbox.id_of("held:o2")).to_be_nil()
end)

local function outbox_row(words: string): string
	return `role:listitem ~"{words}"`
end

test("every outbox send shows with Remove, uploading or stopped, and Remove takes it out", function()
	local app = on_session()
	app:command("waiting_outbox")
	app:frames(30)
	open_queue(app)
	for _, case in { { "Still uploading", "Uploading…" }, { "Gave up", "Didn't send" } } do
		local row = outbox_row(case[1])
		expect(app:tree(`{row} >> role:button "{case[2]}"`)).to_contain("disabled")
		expect(app:has(`{row} >> role:button "Remove"`)).to_be(true)
		expect(app:has(`{row} >> role:button "Send next"`)).to_be(false)
	end
	local _, asked = string.gsub(app:state("calls"), "remove_held:s2:zgx%-asks%-whether%-it%-can", "")
	expect(asked).to_be(1)
	app:hover(outbox_row("Gave up"))
	app:frames(20)
	app:click(`{outbox_row("Gave up")} >> role:button "Remove"`)
	app:frames(30)
	expect(app:state("calls")).to_contain("remove_held:s2:o-stop:m-stop")
	expect(app:has(outbox_row("Gave up"))).to_be(false)
	expect(app:has(outbox_row("Still uploading"))).to_be(true)
	expect(app:state("calls")).never.to_contain("remove_held:s2:o-up")
end)

test("an engine that can't take a send back shows the outbox without Remove", function()
	local app = on_session()
	app:command("engine_without_removal")
	app:command("waiting_outbox")
	app:frames(30)
	open_queue(app)
	for _, words in { "Still uploading", "Gave up" } do
		expect(app:has(outbox_row(words))).to_be(true)
		expect(app:has(`{outbox_row(words)} >> role:button "Remove"`)).to_be(false)
	end
	expect(app:state("calls")).never.to_contain("remove_held:s2:o-")
end)
