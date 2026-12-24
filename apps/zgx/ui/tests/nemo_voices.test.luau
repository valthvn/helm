-- Settings → Nemo and their voice: the languages, and who speaks.
local PAGE = "#settings-page"

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 2600)
	app:frames(30)
	app:command("shell.settings")
	app:frames(20)
	app:click('#settings-nav >> role:tab "Nemo and their voice"')
	app:frames(30)
	return app
end
local function shows(app: any, text: string): boolean
	return app:tree(PAGE):find(text, 1, true) ~= nil
end
local function calls(app: any): string
	return table.concat((app:state("settings_stub_calls") :: any) or {}, " ")
end
local function pick(app: any, select: string, option: string)
	app:click(`{PAGE} >> role:button "{select}"`)
	app:frames(20)
	app:click(`role:menuitem "{option}"`)
	app:frames(20)
end

test("each voice says what it is like, what it weighs and who it owes", function()
	local app = open()
	expect(shows(app, "French voices")).to_be(true)
	expect(shows(app, "English voices")).to_be(true)
	expect(shows(app, "High voice · Scottish accent · 90 MB")).to_be(true)
	expect(app:has(`{PAGE} >> "Siwis (SIWIS, University of Edinburgh) — CC BY 4.0"`)).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("a voice is heard before it is downloaded, and stops when asked", function()
	local app = open()
	app:click(`{PAGE} >> role:button "Listen"[2]`)
	app:frames(5)
	expect(calls(app)).to_contain("speech:hear:siwis")
	expect(calls(app):find("speech:download", 1, true)).to_be_nil()
	app:set_state("speech", { phase = "speaking" })
	app:frames(5)
	app:click(`{PAGE} >> role:button "Stop"`)
	app:frames(5)
	expect(calls(app)).to_contain("speech:stop")
	expect(app:has(`{PAGE} >> role:button "Stop"`)).to_be(false)
	expect(app:error()).to_be_nil()
end)

test("a voice downloaded becomes Nemo's, and one can go back to another", function()
	local app = open()
	for _, id in { "pierre", "siwis" } do
		app:click(`{PAGE} >> role:button "Download"[1]`)
		app:set_state("speech_download", { phase = "downloading", voice = id, bytes = 10000000, total = 90000000 })
		app:frames(5)
		expect(shows(app, "Downloading · 10 MB of 90 MB")).to_be(true)
		app:set_state("speech_download", { phase = "ready", voice = id })
		app:frames(10)
		expect(app:state("settings_nemo_voice_fr")).to_be(id)
	end
	app:click(`{PAGE} >> role:button "Use"`)
	app:frames(10)
	expect(app:state("settings_nemo_voice_fr")).to_be("pierre")
	expect(app:state("settings_nemo_voice_en")).to_be("")
	app:click(`{PAGE} >> role:button "Remove"[2]`)
	app:frames(10)
	expect(calls(app)).to_contain("speech:remove:siwis")
	expect(app:error()).to_be_nil()
end)

test("Nemo can be kept to one language, and only its voices are offered", function()
	local app = open()
	pick(app, "Language Nemo speaks", "French")
	expect(app:state("settings_nemo_speaks")).to_be("fr")
	expect(shows(app, "French voices")).to_be(true)
	expect(shows(app, "English voices")).to_be(false)
	expect(calls(app)).to_contain("nemo.set_language")
	expect(app:error()).to_be_nil()
end)

test("the language heard is only asked for where a model can be told", function()
	local app = open()
	expect(shows(app, "Parakeet Ultra recognises the language by itself.")).to_be(true)
	app:set_state("settings_stub_voice", { cohere = "installed", supported = true })
	app:set_state("settings_dictation_model", "cohere-transcribe-2-q6")
	app:command("shell.settings")
	app:frames(20)
	expect(app:error()).to_be_nil()
end)
