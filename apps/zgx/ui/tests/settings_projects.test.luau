local PAGE = "#settings-page"
local NAV = "#settings-nav"

local function open(page: string, before: { string }?): any
	local app = mount("shell_fixture.luau")
	app:resize(1200, 900)
	app:frames(30)
	for _, c in before or {} do
		app:command(c)
	end
	app:command("shell.settings")
	app:frames(20)
	app:click(`{NAV} >> role:tab "{page}"`)
	app:frames(30)
	return app
end

local function shows(app: any, scope: string, text: string): boolean
	return app:tree(scope):find(text, 1, true) ~= nil
end

local function said(app: any): string
	return (app:state("calls") :: any) or ""
end
local function asked(app: any, entry: string): boolean
	for _, c in (app:state("settings_stub_calls") :: any) or {} do
		if c == entry then
			return true
		end
	end
	return false
end

local function box(app: any, target: string): (number, number, number, number)
	local line = string.match(app:tree(target), "[^\n]+") or ""
	local x, y, w, h = line:match(" (%-?%d+),(%-?%d+) (%d+)x(%d+)")
	return tonumber(x) or 0, tonumber(y) or 0, tonumber(w) or 0, tonumber(h) or 0
end

local function menu(app: any, name: string)
	app:click(`{PAGE} >> role:button "More for {name}"`)
	expect(app:wait('role:menu >> role:button "Rename"', { timeout_ms = 15000 })).to_be(true)
	app:wait('"nothing"', { timeout_ms = 400 })
end

test("Projects lists each device's projects under it, this one first", function()
	local app = open("Projects")
	expect(app:has(`{NAV} >> role:tab "Projects"`)).to_be(true)
	local _, mac_y = box(app, `{PAGE} >> "MacBook Pro"`)
	local _, box_y = box(app, `{PAGE} >> "devbox"`)
	expect(mac_y < box_y).to_be(true)
	expect(shows(app, PAGE, "4 tasks · /work/atlas")).to_be(true)
	expect(shows(app, PAGE, "2 tasks · /srv/borealis")).to_be(true)
	expect(shows(app, PAGE, "This device")).to_be(true)
end)

test("a project renames in place, Enter saving", function()
	local app = open("Projects")
	menu(app, "Atlas")
	app:click('role:menu >> role:button "Rename"')
	app:frames(10)
	expect(app:text(`{PAGE} >> "Name for Atlas"`)).to_be("Atlas")
	app:fill(`{PAGE} >> "Name for Atlas"`, "Atlas Two")
	app:key("Enter")
	app:frames(10)
	expect(said(app)).to_contain("rename_project:atlas:Atlas Two")
	expect(shows(app, PAGE, "Atlas Two")).to_be(true)
	expect(app:has(`{PAGE} >> "Name for Atlas"`)).to_be(false)
end)

test("a project is removed after a confirm that says its folder stays, its running session stopped first", function()
	local app = open("Projects")
	menu(app, "Atlas")
	app:click('role:menu >> role:button "Remove…"')
	app:frames(20)
	local dialog = 'role:dialog "Remove “Atlas”?"'
	expect(app:has(dialog)).to_be(true)
	expect(app:has(`{dialog} >> ~"Its 4 tasks are deleted for good."`)).to_be(true)
	expect(app:has(`{dialog} >> ~"One of them is running now and is stopped first."`)).to_be(true)
	expect(app:has(`{dialog} >> ~"The folder /work/atlas stays on MacBook Pro with all its files. Helm just forgets it."`)).to_be(true)
	app:click(`{dialog} >> role:button "Remove project"`)
	app:frames(30)
	local calls = said(app)
	local stop_at = string.find(calls, "stop:a1", 1, true)
	local delete_at = string.find(calls, "delete_project:atlas", 1, true)
	expect(stop_at ~= nil and delete_at ~= nil and stop_at < delete_at).to_be(true)
	expect(app:state("settings_project_removing_open")).to_be(false)
	expect(shows(app, "#setting-projects", "/work/atlas")).to_be(false)
	expect(shows(app, PAGE, "Borealis")).to_be(true)
end)

test("Show in Finder is offered for this device's folders only", function()
	local app = open("Projects")
	menu(app, "Atlas")
	app:click('role:menu >> role:button "Show in Finder"')
	app:frames(10)
	expect(said(app)).to_contain("reveal:atlas:/work/atlas:")
	menu(app, "Borealis")
	expect(shows(app, "role:menu", "Rename")).to_be(true)
	expect(shows(app, "role:menu", "Show in Finder")).to_be(false)
end)

test("the search finds projects by name or folder, and says when none match", function()
	local app = open("Projects")
	app:fill(`{PAGE} >> "Find a project"`, "srv")
	app:frames(20)
	expect(shows(app, PAGE, "Borealis")).to_be(true)
	expect(shows(app, PAGE, "/work/atlas")).to_be(false)
	app:fill(`{PAGE} >> "Find a project"`, "zzz")
	app:frames(20)
	expect(shows(app, PAGE, "No projects match")).to_be(true)
end)

test("Projects: loading, none and no engine each say so", function()
	local app = open("Projects", { "fixture.nothing_heard" })
	expect(app:has(`{PAGE} >> "Loading…"`)).to_be(true)
	expect(shows(app, PAGE, "No projects yet")).to_be(false)
	app = open("Projects", { "fixture.no_sessions" })
	expect(shows(app, PAGE, "No projects yet")).to_be(true)
	expect(app:has(`{PAGE} >> role:button "Add project"`)).to_be(true)
	app = open("Projects", { "fixture.engine_offline" })
	expect(shows(app, PAGE, "Can't show your projects")).to_be(true)
end)

test("a project's icon and colour change from its row, in the window's one Edit project", function()
	local app = open("Projects")
	local dialog = 'role:dialog "Edit project"'
	app:click(`{PAGE} >> role:button "Change icon for Borealis"`)
	app:frames(40)
	expect(app:has(dialog)).to_be(true)
	expect(app:text(`{dialog} >> role:textbox`)).to_be("Borealis")
	app:key("Escape")
	app:frames(30)
	menu(app, "Borealis")
	app:click('role:menu >> role:button "Change icon…"')
	app:frames(40)
	app:click(`{dialog} >> role:radio "Emoji"`)
	app:frames(20)
	app:fill(`#project-edit-emoji >> role:textbox`, "rocket")
	app:frames(10)
	app:key("Enter")
	app:frames(5)
	app:click(`{dialog} >> role:radio "Amber"`)
	app:frames(5)
	app:click(`{dialog} >> role:button "Save"`)
	app:frames(30)
	expect(said(app)).to_contain("set_project_icon:borealis:🚀::amber")
	expect(app:state("project_edit_open")).to_be(false)
end)

test("an edge without image icons says so plainly, and an emoji still saves", function()
	local app = open("Projects")
	local dialog = 'role:dialog "Edit project"'
	app:click(`{PAGE} >> role:button "Change icon for Borealis"`)
	app:frames(40)
	app:click(`{dialog} >> role:radio "Image"`)
	app:frames(20)
	app:copy_file("assets/favicons/zeron.png", "unavailable.png")
	app:pick({ "unavailable.png" })
	app:click(`#project-edit-drop >> role:button "Choose an image"`)
	app:frames(30)
	app:click(`{dialog} >> role:button "Save"`)
	app:frames(30)
	expect(app:has(dialog)).to_be(true)
	expect(app:has(`#project-edit-error >> "Image icons aren't available for your account yet. Choose an emoji or a color instead."`)).to_be(true)
	expect(said(app)).never.to_contain("set_project_icon")
	app:click(`{dialog} >> role:radio "Emoji"`)
	app:frames(20)
	app:fill(`#project-edit-emoji >> role:textbox`, "rocket")
	app:frames(10)
	app:key("Enter")
	app:frames(5)
	app:click(`{dialog} >> role:button "Save"`)
	app:frames(30)
	expect(said(app)).to_contain("set_project_icon:borealis:🚀::")
	expect(app:state("project_edit_open")).to_be(false)
end)

test("the confirm says how many of a project's sessions are running, or that its only one is", function()
	local app = open("Projects", { "fixture.running_projects" })
	menu(app, "Atlas")
	app:click('role:menu >> role:button "Remove…"')
	app:frames(20)
	local dialog = 'role:dialog "Remove “Atlas”?"'
	expect(app:has(`{dialog} >> ~"2 of them are running now and are stopped first."`)).to_be(true)
	app:key("Escape")
	app:wait('"nothing"', { timeout_ms = 400 })
	menu(app, "Solo")
	app:click('role:menu >> role:button "Remove…"')
	app:frames(20)
	dialog = 'role:dialog "Remove “Solo”?"'
	expect(app:has(`{dialog} >> ~"Its task is deleted for good. It's running now and is stopped first."`)).to_be(true)
end)

test("This device stands right after its name on Projects", function()
	local app = open("Projects")
	local nx, ny, nw = box(app, `{PAGE} >> role:heading "MacBook Pro"`)
	local bx, by = box(app, `{PAGE} >> "This device"`)
	expect(bx > nx + nw and bx - (nx + nw) <= 12).to_be(true)
	expect(math.abs(by - ny) <= 6).to_be(true)
end)

test("a project's level for new tasks is set from its row and shown there", function()
	local app = open("Projects")
	menu(app, "Atlas")
	app:click('role:menu >> role:radio "Supervised"')
	app:frames(20)
	expect(said(app)).to_contain("set_project_access:atlas:supervised")
	expect(shows(app, PAGE, "4 tasks · Supervised · /work/atlas")).to_be(true)
	menu(app, "Atlas")
	app:click('role:menu >> role:radio "The last one you picked"')
	app:frames(20)
	expect(said(app)).to_contain("set_project_access:atlas:none")
	expect(shows(app, PAGE, "4 tasks · /work/atlas")).to_be(true)
end)
