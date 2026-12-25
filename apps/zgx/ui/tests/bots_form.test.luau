-- The Bot form: create with the model picker and a Routine, keep engine errors in the form,
-- pause and resume, and delete only after confirmation.

local function open(): any
	local app = mount("shell_fixture.luau")
	app:resize(1226, 752)
	app:frames(30)
	return app
end

local function calls(app: any): string
	return (app:state("calls") :: any) or ""
end

local function box(app: any, target: string): (number, number, number, number)
	local line = string.match(app:tree(target), "^%s*@[^\n]+") or ""
	local x, y, w, h = line:match(" (%-?%d+),(%-?%d+) (%d+)x(%d+)")
	return tonumber(x) or 0, tonumber(y) or 0, tonumber(w) or 0, tonumber(h) or 0
end

test("New Bot validates, shows an engine error in the form, then creates with its Routine", function()
	local app = open()
	app:click("#bots-add")
	app:frames(30)
	expect(app:has('role:dialog "New Bot"')).to_be(true)
	expect(app:has("#bot-form")).to_be(true)
	expect(app:has('#bot-form-model >> role:button "Model"')).to_be(true)
	expect(app:has('#bot-form-face >> role:radio "Watch"')).to_be(true)
	expect(app:has('#bot-form-project >> role:button "Project"')).to_be(true)
	expect(app:has('#bot-form-agent >> role:button "Agent"')).to_be(true)
	expect(app:state("bot_form_model")).to_be("opus")
	local _, _, project_w = box(app, '#bot-form-project >> role:button "Project"')
	local _, _, agent_w = box(app, '#bot-form-agent >> role:button "Agent"')
	local _, _, model_w = box(app, '#bot-form-model >> role:button "Model"')
	expect(math.abs(model_w - project_w) <= 1).to_be(true)
	expect(math.abs(model_w - agent_w) <= 1).to_be(true)
	app:click("#bot-form-face-courrier")
	app:frames(10)
	app:click('#bot-form-project >> role:button "Project"')
	app:frames(10)
	app:click('role:menuitem "Borealis"')
	app:frames(10)
	app:click('#bot-form-model >> role:button "Model"')
	app:frames(15)
	app:click('role:option "Opus Next"')
	app:frames(15)

	app:click('role:dialog "New Bot" >> role:button "Create"')
	app:frames(10)
	expect(app:has('#bot-form-error >> "Give this Bot a name."')).to_be(true)

	app:fill('#bot-form-name >> role:textbox', "Veille")
	app:fill('#bot-form-mission >> role:textbox', "Me dire ce qui change.")
	app:click("#bot-form-add-routine")
	app:frames(15)
	app:fill('#bot-form-routine-1 >> role:textbox "Instruction"', "Relire les PR")
	app:command("fixture.bot_error")
	app:click('role:dialog "New Bot" >> role:button "Create"')
	app:frames(25)
	expect(app:has('role:dialog "New Bot"')).to_be(true)
	expect(app:has('#bot-form-error >> "The engine refused this Bot"')).to_be(true)

	app:command("fixture.bot_ok")
	app:click('role:dialog "New Bot" >> role:button "Create"')
	app:frames(45)
	expect(app:has('role:dialog "New Bot"')).to_be(false)
	expect(calls(app)).to_contain("bots:create:Veille:courrier:borealis:claude-code:opus-next")
	expect(calls(app)).to_contain("bots:routine:add:b11:Relire les PR")
	expect(app:state("shell_route_path")).to_be("/session/bot-b11")
	expect(app:error()).to_be_nil()
end)

test("editing pauses and resumes at once, and delete waits for confirmation", function()
	local app = open()
	app:command("fixture.bots")
	app:frames(20)
	app:click("#bot-row-veille")
	app:frames(45)
	app:click("#bot-panel-edit")
	app:frames(30)
	expect(app:has('role:dialog "Edit Veille technique"')).to_be(true)
	expect(app:has('#bot-form-routine-1 >> role:textbox "Instruction"')).to_be(true)
	app:fill('#bot-form-name >> role:textbox', "Veille calme")
	app:click("#bot-form-face-courrier")
	app:frames(10)
	app:click("#bot-form-pause")
	app:frames(25)
	expect(calls(app)).to_contain("bots:pause:veille:true")
	expect(app:has('#bot-form-pause >> "Resume"')).to_be(true)
	app:click("#bot-form-pause")
	app:frames(25)
	expect(calls(app)).to_contain("bots:pause:veille:false")
	expect(app:has('#bot-form-pause >> "Pause"')).to_be(true)

	app:fill('#bot-form-routine-1 >> role:textbox "Instruction"', "Résumé du soir")
	app:click('role:dialog "Edit Veille technique" >> role:button "Save"')
	app:frames(60)
	expect(calls(app)).to_contain("bots:change:Veille calme:courrier:claude-code:sonnet")
	expect(calls(app)).to_contain("bots:routine:change:r-veille:Résumé du soir")
	expect(app:state("bot_form_open")).to_be(false)
	expect(app:has('#bot-row-veille >> "Veille calme"')).to_be(true)
	app:click("#bot-panel-edit")
	app:frames(30)
	expect(app:has('role:dialog "Edit Veille calme"')).to_be(true)

	app:click("#bot-form-delete")
	app:frames(20)
	expect(app:has('role:dialog "Delete this Bot?"')).to_be(true)
	expect(calls(app)).never.to_contain("bots:delete")
	app:click('role:dialog "Delete this Bot?" >> role:button "Delete"')
	app:frames(40)
	expect(calls(app)).to_contain("bots:delete:veille")
	expect(app:has('role:dialog "Edit Veille calme"')).to_be(false)
	expect(app:has("#bot-row-veille")).to_be(false)
	expect(app:state("shell_route_path")).to_be("/")
	expect(app:error()).to_be_nil()
end)

test("a paused working Bot reads paused, and resuming shows working again", function()
	local app = open()
	app:command("fixture.bots")
	app:frames(20)
	expect(app:has('#bot-row-relecture >> "working"')).to_be(true)
	app:click("#bot-row-relecture")
	app:frames(45)
	app:click("#bot-panel-edit")
	app:frames(30)
	app:click("#bot-form-pause")
	app:frames(25)
	app:click('role:dialog "Edit Relecture des PR" >> role:button "Cancel"')
	app:frames(25)
	expect(app:has('#bot-row-relecture >> "paused"')).to_be(true)
	expect(app:has('#bot-row-relecture >> "working"')).to_be(false)

	app:click("#bot-panel-edit")
	app:frames(30)
	app:click("#bot-form-pause")
	app:frames(25)
	app:click('role:dialog "Edit Relecture des PR" >> role:button "Cancel"')
	app:frames(25)
	expect(app:has('#bot-row-relecture >> "working"')).to_be(true)
	expect(app:error()).to_be_nil()
end)

test("New Bot preselects the harness's marked default model", function()
	local app = open()
	app:set_state("chat.catalog", {
		state = "ready",
		complete = true,
		harnesses = { { id = "claude-code", label = "Claude", mark = "claude" } },
		models = {
			{ value = "claude-code/opus", label = "Opus", harness = "claude-code" },
			{ value = "claude-code/sonnet", label = "Sonnet", harness = "claude-code", default = true },
		},
	})
	app:click("#bots-add")
	app:frames(30)
	expect(app:state("bot_form_model")).to_be("claude-code/sonnet")
	expect(app:tree("#bot-form-model"):find("Sonnet", 1, true) ~= nil).to_be(true)
	expect(app:error()).to_be_nil()
end)
