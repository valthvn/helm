local function chat(id: string, status: string?, turn: string?, fresh: boolean?): any
	return {
		id = id,
		title = id,
		device = "here",
		status = status,
		updated = 0,
		created = 0,
		turn = turn,
		turn_fresh = if fresh == nil then true else fresh,
	}
end

local function publish(app: any, chats: { any })
	app:set_state("sessions", {
		state = "ready",
		devices = {},
		projects = {},
		chats = chats,
		archived = {},
		places = { pinned = {}, sections = {} },
		places_ready = true,
	})
	app:frames(2)
end

local function played(app: any): { string }
	local out = {}
	for _, c in (app:state("settings_stub_calls") :: any) or {} do
		local sound = string.match(c, "^sound%.play:(.+)$")
		if sound then
			table.insert(out, sound)
		end
	end
	return out
end

local function notified(app: any): string
	local out = {}
	for _, c in (app:state("settings_stub_calls") :: any) or {} do
		local told = string.match(c, "^notify:(.+)$")
		if told then
			table.insert(out, told)
		end
	end
	return table.concat(out, ";")
end

local function settle(app: any)
	app:wait("#never-shown", { timeout_ms = 2400 })
	app:frames(3)
end

local function open(chats: { any }): any
	local app = mount("chimes_fixture.luau")
	publish(app, chats)
	return app
end

test("chimes: your own send never rings done", function()
	local app = open({ chat("a", nil, "t1") })
	publish(app, { chat("a", "done", "t1") })
	publish(app, { chat("a", "working", "t1") })
	publish(app, { chat("a", "working", "t2") })
	publish(app, { chat("a", "done", "t3") })
	publish(app, { chat("a", "working", "t3") })
	settle(app)
	expect(#played(app)).to_be(0)

	publish(app, { chat("a", "done", "t4") })
	expect(#played(app)).to_be(0)
	settle(app)
	expect(table.concat(played(app), ",")).to_be("done")
	settle(app)
	expect(#played(app)).to_be(1)
end)

test("chimes: a chat's first turn finishing rings done", function()
	local app = open({ chat("new", "working", nil) })
	publish(app, { chat("new", "done", "t1") })
	settle(app)
	expect(table.concat(played(app), ",")).to_be("done")
end)

test("chimes: an old row coming back, or a session row returning, never rings", function()
	local app = open({ chat("a", nil, "t1") })
	publish(app, { chat("a", "done", "t2", false) })
	publish(app, { chat("a", nil, nil) })
	publish(app, { chat("a", nil, "t2") })
	settle(app)
	expect(#played(app)).to_be(0)
end)

test("chimes: questions and failures ring at once", function()
	local app = open({ chat("q", "working", "t1"), chat("f", "working", "t1") })
	publish(app, { chat("q", "input", "t1"), chat("f", "working", "t1") })
	expect(table.concat(played(app), ",")).to_be("request")
	publish(app, { chat("q", "input", "t1"), chat("f", "failed", "t1") })
	expect(table.concat(played(app), ",")).to_be("request,attention")
end)

test("chimes: Task completed off keeps done quiet, the rest still ring", function()
	local app = open({ chat("a", "working", "t1") })
	app:set_state("settings_sound_done", false)
	publish(app, { chat("a", "done", "t2") })
	settle(app)
	expect(#played(app)).to_be(0)
	publish(app, { chat("a", "input", "t2") })
	expect(table.concat(played(app), ",")).to_be("request")
end)

test("notifications: tasks that end together share one, and only out of Helm", function()
	local working = { chat("a", "working", "t1"), chat("b", "working", "t1") }
	local ended = { chat("a", "limited", "t1"), chat("b", "input", "t1") }
	local app = open(working)
	publish(app, ended)
	settle(app)
	expect(notified(app)).to_be("")
	app:command("fixture.banners_always")
	publish(app, working)
	publish(app, { ended[1], working[2] })
	publish(app, ended)
	settle(app)
	expect(notified(app)).to_be("News of 2 tasks|a: Paused: no quota left\nb: Waiting for you")
	publish(app, { ended[1], chat("b", "failed", "t1") })
	settle(app)
	expect(notified(app)).to_contain(";b|Stopped by an error")
	local before = notified(app)
	app:command("fixture.banners_off")
	publish(app, working)
	publish(app, ended)
	settle(app)
	expect(notified(app)).to_be(before)
	expect(app:error()).to_be_nil()
end)

test("in a call a task that ends makes no sound: it waits to be said, or for the end of the call", function()
	local app = open({ chat("a", "working", "t1") })
	app:set_state("nemo.call", { phase = "listening", muted = false })
	publish(app, { chat("a", "input", "t1") })
	expect(#played(app)).to_be(0)
	expect(#(app:state("nemo_news") :: any)).to_be(1)
	app:set_state("nemo.call", { phase = "off", muted = false })
	app:frames(4)
	expect(table.concat(played(app), ",")).to_be("request")
	expect(#(app:state("nemo_news") :: any)).to_be(0)
	expect(app:error()).to_be_nil()
end)

test("what Nemo asks out of a call rings once and says what it is about", function()
	local app = open({})
	app:command("fixture.banners_always")
	local ask = { id = "1", what = "keep", target = "a", title = "Menu" }
	app:set_state("nemo.asks", { ask })
	app:frames(4)
	app:set_state("nemo.asks", { ask })
	app:frames(4)
	expect(table.concat(played(app), ",")).to_be("request")
	expect(notified(app)).to_be("Nemo needs your word|Keep the work of “Menu”?")
	expect(app:error()).to_be_nil()
end)
