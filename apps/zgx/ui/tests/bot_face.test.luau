-- Bots get dotted faces of their own, sharp at every size the screens ask for.

local function box(app: any, target: string): (number, number)
	local line = string.match(app:tree(target), "^%s*@[^\n]+") or ""
	local w, h = line:match(" (%d+)x(%d+)")
	return tonumber(w) or 0, tonumber(h) or 0
end

test("Bot faces draw at 22, 34, 52 and 112, with eight distinct known designs", function()
	local app = mount("bot_face_fixture.luau")
	app:resize(720, 240)
	app:frames(30)
	for key, size in { veille = 22, relecture = 34, courrier = 52, atelier = 112, guet = 22, chronique = 34, sentinelle = 52, messager = 112 } do
		local w, h = box(app, `#bot-face-{key}`)
		expect(w).to_be(size)
		expect(h).to_be(size)
	end
	app:command("fixture.bot_face_parts")
	app:frames(5)
	local all = app:state("fixture_bot_face_parts") :: any
	local seen: { [string]: boolean } = {}
	for _, key in { "veille", "relecture", "courrier", "atelier", "guet", "chronique", "sentinelle", "messager" } do
		expect(seen[all[key]]).to_be(nil)
		seen[all[key]] = true
	end
	expect(app:error()).to_be_nil()
end)

test("an unknown Bot face key is stable, and the same key draws the same face", function()
	local app = mount("bot_face_fixture.luau")
	app:resize(720, 240)
	app:frames(20)
	app:command("fixture.bot_face_parts")
	app:frames(5)
	local first = (app:state("fixture_bot_face_parts") :: any).unknown
	app:command("fixture.bot_face_parts")
	app:frames(5)
	expect((app:state("fixture_bot_face_parts") :: any).unknown).to_be(first)
	expect(app:has("#bot-face-unknown")).to_be(true)
	expect(app:has("#bot-face-unknown-again")).to_be(true)
	expect(app:error()).to_be_nil()
end)
