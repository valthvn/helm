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
	app:command("shell.toggle_files")
	app:frames(40)
	show_task(app, "Write the docs")
	expect(selected(app, "preview", "a2")).to_be(true)
	show_task(app, "Fix the build")
	expect((app:state("shell_panel_open") :: any).a1).to_be(false)
	expect(app:state("shell_files_shown_width")).to_be(0)
end)

test("Nemo's card opens the one conversation with Nemo, with no list of tasks holding it", function()
	local app = open(true)
	show_task(app, "Fix the build")
	expect(app:has("#nemo-welcome")).to_be(false)
	app:click("#nemo-card")
	app:frames(40)
	expect(app:state("shell_route_path")).to_be("/session/nemo-1")
	expect(app:has("#nemo-welcome")).to_be(true)
	expect(app:has("#nemo-fresh")).to_be(false)
	expect(app:state("shell_files_shown_width")).to_be(0)
	expect(app:error()).to_be_nil()
end)

test("what is written there goes to Nemo, with no project, branch or access to choose", function()
	local app = open()
	app:click("#nemo-card")
	app:frames(40)
	expect(app:has("#nemo-brain")).to_be(true)
	expect(app:has('#composer-toolbar >> role:button "Branch"')).to_be(false)
	app:type('role:textbox', "Fix the build")
	app:key("Enter")
	app:frames(20)
	local sent = app:state("fixture_sent") :: any
	expect(#sent).to_be(1)
	expect(sent[1].session).to_be("nemo-1")
	expect(sent[1].text).to_be("Fix the build")
end)

test("another brain waits for the next conversation once this one has started", function()
	local app = open()
	app:command("fixture.nemo_talks")
	app:click("#nemo-card")
	app:frames(40)
	expect(app:has("#nemo-welcome")).to_be(false)
	expect(app:has('role:button "Brain: Sonnet"')).to_be(true)
	app:click("#nemo-brain")
	app:frames(30)
	app:click('"Opus Next"')
	app:frames(30)
	expect(app:state("calls")).to_contain("nemo:brain:claude-code/opus-next")
	expect(app:has('role:button "Brain: Sonnet"')).to_be(true)
	-- The notice offers the same as the bar's own button.
	app:click('role:status >> role:button "New conversation"')
	app:frames(40)
	expect(app:state("shell_route_path")).to_be("/session/nemo-2")
	expect(app:has("#nemo-welcome")).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("a task Nemo started opens from what they said", function()
	local app = open()
	app:command("fixture.nemo_talks")
	app:click("#nemo-card")
	app:frames(40)
	expect(app:has('#chat-session >> "Write the docs"')).to_be(true)
end)

test("what Nemo may not do alone waits for a yes or a no, each for that one thing", function()
	local app = open()
	expect(app:has("#nemo-yes")).to_be(false)
	app:command("fixture.nemo_asks")
	app:frames(20)
	expect(app:has('#nemo-card >> "Keep the work of “Write the docs”?"')).to_be(true)
	expect(app:has("#nemo-yes")).to_be(true)
	show_task(app, "Fix the build")
	expect(app:has("#nemo-asks")).to_be(false)
	app:click("#nemo-card")
	app:frames(40)
	expect(app:has('"Stop your task “Fix the build”?"')).to_be(true)
	app:click('#nemo-ask-stop >> role:button "Refuse"')
	app:frames(30)
	expect(app:state("calls")).to_contain("nemo:refuse:s1")
	expect(app:has("#nemo-ask-stop")).to_be(false)
	app:click('#nemo-ask-keep >> role:button "Allow"')
	app:frames(30)
	expect(app:state("calls")).to_contain("nemo:allow:k1")
	expect(app:has("#nemo-asks")).to_be(false)
	-- What came of it is said when nothing could be merged.
	expect(app:tree()).to_contain("README.md")
	expect(app:error()).to_be_nil()
end)

test("what tasks wait for is said under Nemo, and See opens each in turn", function()
	local app = open()
	app:command("ask")
	app:frames(20)
	expect(app:has('#nemo-card >> "A request is waiting for you"')).to_be(true)
	expect(app:has('#shell-sidebar >> "asks"')).to_be(true)
	expect(app:has("#chat-session")).to_be(false)
	app:click("#nemo-waiting")
	app:frames(40)
	expect(app:has("#chat-session")).to_be(true)
end)

test("a question from Nemo is answered from the left column, whatever page is open", function()
	local app = open()
	app:command("fixture.nemo_asks")
	show_task(app, "Fix the build")
	app:click("#nemo-yes")
	app:frames(30)
	expect(app:state("calls")).to_contain("nemo:allow:k1")
	expect(app:has("#chat-session")).to_be(true)
	expect(app:has('#nemo-card >> "Stop your task “Fix the build”?"')).to_be(true)
	app:click("#nemo-see")
	app:frames(40)
	expect(app:has("#nemo-asks")).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("without an agent to think with, Nemo says which to set up", function()
	local app = open()
	app:command("fixture.nemo_missing")
	app:click("#nemo-card")
	app:frames(40)
	expect(app:has('"Nemo needs an agent to think with"')).to_be(true)
	app:click('role:button "Set up"')
	app:frames(30)
	expect(app:state("shell_route_path")).to_be("/settings/providers")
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

test("a task that worked in a copy of its own says how many lines it changed", function()
	local app = open()
	expect(app:has('#shell-sidebar >> role:button "Write the docs" >> "+42"')).to_be(true)
	expect(app:has('#shell-sidebar >> role:button "Write the docs" >> "−7"')).to_be(true)
	expect(app:has('#shell-sidebar >> role:button "Fix the build" >> "+42"')).to_be(false)
end)

test("the page is drawn over shaded corners, or over a wave when that is chosen", function()
	local app = open()
	app:click('#shell-sidebar >> role:button "Fix the build"')
	app:frames(20)
	expect(app:has("#page-wave")).to_be(false)
	expect(app:has(".corner-shade[1]")).to_be(true)
	app:command("shell.settings")
	app:frames(20)
	app:click("#settings-nav >> role:tab \"Appearance\"")
	app:frames(20)
	app:click('role:radio "Wave"')
	app:frames(10)
	expect(app:state("shell_backdrop")).to_be("wave")
	expect(app:has("#page-wave")).to_be(false)
	app:click('role:button "Back to tasks"')
	app:frames(20)
	expect(app:has("#page-wave")).to_be(true)
	expect(app:has(".corner-shade[1]")).to_be(false)
end)
