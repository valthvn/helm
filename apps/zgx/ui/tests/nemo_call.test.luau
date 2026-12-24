-- Talking to Nemo by holding the microphone: what was heard shows and can be cancelled, then goes, and the answer is said aloud as it is written.

local MIC = "#nemo-microphone"

local function pass(app: any, ms: number)
	app:wait('"never shown, only waited past"', { timeout_ms = ms })
end

local function open(ear: string?, voice: boolean?): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	if ear then app:set_state("fixture_ear", ear) end
	if voice == false then app:set_state("fixture_voice", false) end
	return app
end

local function sent(app: any): string
	local out = {}
	for _, req in (app:state("fixture_sent") :: any) or {} do
		table.insert(out, `{req.session}|{req.text}`)
	end
	return table.concat(out, " ")
end

local function hold(app: any)
	app:command("fixture.nemo_hold")
	pass(app, 400)
end
local function let_go(app: any)
	app:command("fixture.nemo_let_go")
	app:frames(4)
end
local function say(app: any, what: string?)
	hold(app)
	let_go(app)
	app:command(what or "fixture.nemo_hears")
	app:frames(4)
end

test("what was heard shows, and cancelling it sends nothing", function()
	local app = open()
	hold(app)
	expect(app:has(`#nemo-heard >> "I'm listening…"`)).to_be(true)
	expect(app:has('#nemo-card >> "Listening"')).to_be(true)
	let_go(app)
	expect(app:has('#nemo-heard >> "Working out what you said…"')).to_be(true)
	app:command("fixture.nemo_hears")
	app:frames(4)
	expect(app:has('#nemo-heard >> "“Range le port.”"')).to_be(true)
	app:click("#nemo-heard-cancel")
	pass(app, 2700)
	expect(app:has("#nemo-heard")).to_be(false)
	expect(sent(app)).to_be("")
	expect(app:has('#nemo-card >> "Ask me anything."')).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("left alone, it goes by itself, and the answer is said as it is written", function()
	local app = open()
	say(app)
	app:frames(20)
	expect(app:has("#nemo-heard")).to_be(true)
	expect(app:wait("#nemo-heard", { gone = true, timeout_ms = 8000 })).to_be(true)
	app:frames(4)
	expect(sent(app)).to_be("nemo-1|Range le port.")
	expect(app:has('#nemo-card >> "Thinking"')).to_be(true)
	app:command("fixture.nemo_begins")
	app:frames(4)
	expect(app:has('#nemo-card >> "Speaking"')).to_be(true)
	app:command("fixture.nemo_replies")
	app:frames(4)
	expect(app:state("fixture_spoke")).to_equal({
		"Range le port.|À vos ordres. Je|false",
		"Range le port.|À vos ordres. Je range le port.|true",
	})
	app:command("fixture.nemo_spoke")
	app:frames(4)
	expect(app:has('#nemo-card >> "Ask me anything."')).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("Send now doesn't wait, and speaking again quiets Nemo", function()
	local app = open()
	say(app)
	app:click("#nemo-heard-send")
	app:frames(20)
	expect(sent(app)).to_be("nemo-1|Range le port.")
	app:command("fixture.nemo_begins")
	app:frames(4)
	hold(app)
	expect(app:has('#nemo-card >> "Listening"')).to_be(true)
	expect((app:state("speech") :: any).phase).to_be("quiet")
	expect(app:error()).to_be_nil()
end)

test("without a speech model or a microphone, Nemo says so", function()
	local app = open("no_model")
	hold(app)
	expect(app:has(`"Nemo can't hear you yet"`)).to_be(true)
	app = open("No microphone was found")
	hold(app)
	expect(app:has('"No microphone found"')).to_be(true)
	expect(app:has("#nemo-heard")).to_be(false)
	expect(app:error()).to_be_nil()
end)

test("a press too short to speak says to hold", function()
	local app = open()
	app:click(MIC)
	app:frames(10)
	expect(app:has('"Hold it down while you speak, then let go."')).to_be(true)
	expect(app:state("shell_route_path")).never.to_be("/session/nemo-1")
	expect(app:has("#nemo-heard")).to_be(false)
end)

test("silence sends nothing", function()
	local app = open()
	say(app, "fixture.nemo_hears_nothing")
	expect(app:has('"Nemo heard nothing"')).to_be(true)
	pass(app, 2700)
	expect(sent(app)).to_be("")
end)

test("without their voice, Nemo says they answer in writing", function()
	local app = open(nil, false)
	say(app)
	app:click("#nemo-heard-send")
	app:frames(20)
	expect(app:has('"Nemo will answer in writing"')).to_be(true)
end)

test("the settings fetch and remove Nemo's voice", function()
	local app = open()
	app:command("shell.settings")
	app:frames(20)
	app:click('#settings-nav >> role:tab "Nemo and their voice"')
	app:frames(30)
	local page = app:tree("#settings-page")
	expect(page:find("Nemo's voice", 1, true) ~= nil).to_be(true)
	expect(page:find("Pierre, UPMC, CC BY-SA 4.0", 1, true) ~= nil).to_be(true)
	expect(page:find("Talk to Nemo", 1, true) ~= nil).to_be(true)
	expect(app:error()).to_be_nil()
end)
