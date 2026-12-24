-- Nemo's first call, once Helm is set up.

local function open(how: string): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	app:set_state("nemo.first_call", how)
	app:frames(20)
	return app
end
local function said(app: any): string
	return table.concat((app:state("fixture_spoke") :: any) or {}, ";")
end

test("Nemo rings once their voice is here, and speaks first", function()
	local app = open("voice")
	expect(app:state("calls")).to_contain("nemo:open")
	app:set_state("speech_download", { phase = "downloading", bytes = 0, total = 167000000 })
	app:frames(20)
	expect(app:has("#nemo-voice-coming")).to_be(true)
	expect(app:has('"Nemo is calling you"')).to_be(false)
	app:set_state("speech_download", { phase = "ready" })
	app:frames(20)
	-- They wait for as long as it takes.
	app:frames(1500)
	expect(app:has('"Nemo is calling you"')).to_be(true)
	expect(said(app)).to_be("")
	app:click('role:button "Answer"')
	app:frames(20)
	expect(app:has('"Nemo is calling you"')).to_be(false)
	expect(said(app)).to_be("greet en")
	expect(app:error()).to_be_nil()
end)

test("a voice that didn't arrive can be fetched again, and only the first call is greeted", function()
	local app = open("voice")
	expect(app:has('"Nemo’s voice isn’t here yet"')).to_be(true)
	app:click('role:button "Try again"')
	app:set_state("speech_download", { phase = "ready" })
	app:frames(20)
	app:command("shell.call_nemo")
	app:frames(20)
	expect(app:has('"Nemo is calling you"')).to_be(false)
	app:command("fixture.nemo_spoke")
	app:command("shell.call_nemo")
	app:frames(20)
	app:command("shell.call_nemo")
	app:frames(20)
	expect(said(app)).to_be("greet en")
	expect(app:error()).to_be_nil()
end)

test("without the voice, only Nemo's page opens", function()
	local app = open("text")
	expect(app:state("calls")).to_contain("nemo:open")
	expect(app:has('"Nemo is calling you"')).to_be(false)
	expect(app:has("#nemo-voice-coming")).to_be(false)
	expect(app:error()).to_be_nil()
end)
