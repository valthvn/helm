-- What Nemo shows opens where the person is looking, and never takes them away from something else.

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1400, 860)
	app:frames(20)
	return app
end

local function with_nemo(app: any)
	app:click("#nemo-card")
	app:frames(40)
end

local function show(app: any, what: string)
	app:command(`fixture.shown_{what}`)
	app:frames(30)
end

local function tabs(app: any, chat: string): string
	local s = ((app:state("panel_sessions") :: any) or {})[`chat:{chat}`]
	local out: { string } = {}
	for _, t in if s then s.tabs else {} do
		table.insert(out, `{if t.id == s.active then "*" else ""}{t.url or t.path or t.plugin_kind or t.kind}`)
	end
	return table.concat(out, " ")
end

local PAGE, PREVIEW = "http://page-1.shown.localhost:7331/", "http://web.docs.localhost:7331/"

test("a page and a preview open beside the conversation with Nemo", function()
	local app = open()
	with_nemo(app)
	show(app, "page")
	expect(tabs(app, "nemo-1")).to_be(`*{PAGE}`)
	expect((app:state("shell_panel_open") :: any)["nemo-1"]).to_be(true)
	expect(app:has("#panel-place-preview")).to_be(true)
	expect(app:has("#panel-place-files")).to_be(false)
	show(app, "preview")
	expect(tabs(app, "nemo-1")).to_be(`{PAGE} *{PREVIEW}`)
	expect(app:state("shell_route_path")).to_be("/session/nemo-1")
	expect(app:error()).to_be_nil()
end)

test("a file and changes open in their task", function()
	local app = open()
	with_nemo(app)
	show(app, "file")
	expect(app:state("shell_route_path")).to_be("/session/a2")
	expect(tabs(app, "a2")).to_be("*README.md")
	expect((app:state("shell_panel_open") :: any).a2).to_be(true)
	show(app, "changes")
	expect(tabs(app, "a2")).to_be("README.md *git-changes")
	expect(app:error()).to_be_nil()
end)

test("someone busy in another task is offered it, not moved", function()
	local app = open()
	app:click('#shell-sidebar >> role:button "Fix the build"')
	app:frames(30)
	show(app, "file")
	expect(app:state("shell_route_path")).to_be("/session/a1")
	expect(tabs(app, "a1")).to_be("")
	app:click('role:button "See it"')
	app:frames(30)
	expect(app:state("shell_route_path")).to_be("/session/a2")
	expect(tabs(app, "a2")).to_be("*README.md")
end)

test("the preview of a task that finishes opens by itself, once, and waits in the task when they are elsewhere", function()
	local app = open()
	app:set_state("screens/settings/prefs.luau::settings_open_panel_with_task", true)
	app:click('#shell-sidebar >> role:button "Write the docs"')
	app:frames(30)
	expect(tabs(app, "a2")).to_be("*browser")
	show(app, "finished")
	expect(tabs(app, "a2")).to_be(`*{PREVIEW}`)
	show(app, "finished")
	expect(tabs(app, "a2")).to_be(`*{PREVIEW}`)

	local away = open()
	away:click('#shell-sidebar >> role:button "Fix the build"')
	away:frames(30)
	show(away, "finished")
	expect(away:state("shell_route_path")).to_be("/session/a1")
	expect(tabs(away, "a1")).to_be("")
	expect(tabs(away, "a2")).to_be(`*{PREVIEW}`)
	expect(away:has('role:button "See it"')).to_be(false)
	expect(away:error()).to_be_nil()
end)
