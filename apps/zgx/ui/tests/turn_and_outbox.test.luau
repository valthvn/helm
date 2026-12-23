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
