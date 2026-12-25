-- Nemo's face says what they are doing, to the eye and to a screen reader.

local MOODS = {
	{ "idle", "Nemo, the captain", "Ask me anything." },
	{ "listening", "Nemo, the captain, listening", "Listening" },
	{ "thinking", "Nemo, the captain, thinking", "Thinking" },
	{ "speaking", "Nemo, the captain, speaking", "Speaking" },
}

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 800)
	app:frames(20)
	app:click("#nemo-card")
	app:frames(40)
	return app
end

test("each thing Nemo does has a name, on the card, and in the centre once the sidebar is away", function()
	local app = open()
	for _, it in MOODS do
		if it[1] ~= "idle" then
			app:command(`fixture.nemo_{it[1]}`)
			app:frames(20)
		end
		expect(app:has(`#nemo-card >> role:img "{it[2]}"`)).to_be(true)
		expect(app:has(`#nemo-card >> "{it[3]}"`)).to_be(true)
	end
	expect(app:has(`#nemo-welcome >> role:img "{MOODS[#MOODS][2]}"`)).to_be(false)
	app:command("shell.toggle_sidebar")
	app:frames(40)
	expect(app:has(`#nemo-welcome >> role:img "{MOODS[#MOODS][2]}"`)).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("outside a call, Nemo thinks while an answer is on its way", function()
	local app = open()
	app:command("fixture.nemo_busy")
	app:frames(20)
	expect(app:has('#nemo-card >> "Thinking"')).to_be(true)
end)
