-- The main screen as the person meets it: Nemo and what is left of each subscription on the left, a task's agent and state in its row, and its panel open on Preview.

local function open(with_panel: boolean?): any
	local app = mount("shell_fixture.luau")
	app:resize(1400, 860)
	app:frames(30)
	if with_panel then
		app:set_state("screens/settings/prefs.luau::settings_open_panel_with_task", true)
		app:frames(10)
	end
	return app
end

local function show_task(app: any, title: string)
	app:click(`#shell-sidebar >> role:button "{title}"`)
	app:frames(40)
end

local function kinds(app: any, id: string): string
	local s = ((app:state("panel_sessions") :: any) or {})[`chat:{id}`]
	local out: { string } = {}
	for _, t in if s then s.tabs else {} do
		table.insert(out, t.kind)
	end
	return table.concat(out, ",")
end

-- The view in front: the kind of its open tab.
local KIND = { preview = "browser", changes = "plugin", files = "files", terminal = "terminal" }
local function selected(app: any, place: string, id: string?): boolean
	local s = ((app:state("panel_sessions") :: any) or {})[`chat:{id or "a1"}`]
	for _, t in if s then s.tabs else {} do
		if t.id == s.active then
			return t.kind == KIND[place]
		end
	end
	return false
end

test("a task's row says its agent and whether it works, waits for you or is finished", function()
	local app = open()
	expect(app:has('#shell-sidebar >> role:button "Fix the build" >> "Claude · Working"')).to_be(true)
	expect(app:has('#shell-sidebar >> role:button "Write the docs" >> "Codex · Finished"')).to_be(true)
	expect(app:has('#shell-sidebar >> role:button "Ship the release" >> "Claude · Waiting for you"')).to_be(true)
end)

test("a task opens with its panel on Preview, the keyboard left to the message", function()
	local app = open(true)
	show_task(app, "Fix the build")
	expect(kinds(app, "a1")).to_be("browser")
	expect(selected(app, "preview")).to_be(true)
	expect(app:tree("#panel")).never.to_contain("focused")
	expect(app:error()).to_be_nil()
end)

test("each view is one press away, and coming back finds what was open", function()
	local app = open(true)
	show_task(app, "Fix the build")
	for _, step in { { "changes", "browser,plugin" }, { "files", "browser,plugin,files" }, { "terminal", "browser,plugin,files,terminal" } } do
		app:click(`#panel-place-{step[1]}`)
		app:frames(20)
		expect(kinds(app, "a1")).to_be(step[2])
		expect(selected(app, step[1])).to_be(true)
	end
	app:click("#panel-place-preview")
	app:frames(20)
	expect(kinds(app, "a1")).to_be("browser,plugin,files,terminal")
	expect(selected(app, "preview")).to_be(true)
	expect(selected(app, "terminal")).to_be(false)
end)

test("a panel closed stays closed for that task, and another task's opens still", function()
	local app = open(true)
	show_task(app, "Fix the build")
	app:click('#titlebar >> role:button "Panel"')
	app:frames(40)
	show_task(app, "Write the docs")
	expect(selected(app, "preview", "a2")).to_be(true)
	show_task(app, "Fix the build")
	expect((app:state("shell_panel_open") :: any).a1).to_be(false)
	expect(app:state("shell_files_shown_width")).to_be(0)
end)

test("Nemo's card goes to Nemo's page from a task", function()
	local app = open()
	show_task(app, "Fix the build")
	expect(app:has("#nemo-portrait")).to_be(false)
	app:click("#nemo-card")
	app:frames(30)
	expect(app:state("shell_route_path")).to_be("/")
	expect(app:has("#nemo-portrait")).to_be(true)
	app:resize(1400, 420)
	app:frames(20)
	expect(app:has("#nemo-portrait")).to_be(false)
end)

test("what is left of each subscription is by the window that runs out first", function()
	local app = open()
	expect(app:has("#quotas")).to_be(false)
	app:command("fixture.quotas")
	app:frames(20)
	expect(app:has('role:button "Claude: 38% left"')).to_be(true)
	expect(app:has('role:button "Codex · b@example.test: 15% left"')).to_be(true)
	expect(app:has('role:button "Codex · c@example.test: 100% left"')).to_be(true)
	app:click('role:button "Claude: 38% left"')
	app:frames(30)
	expect(app:state("shell_route_path")).to_be("/settings/providers")
end)
