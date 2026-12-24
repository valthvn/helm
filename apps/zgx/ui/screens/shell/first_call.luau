-- Helm was just set up: Nemo's conversation is open, and they ring as soon as their voice is on this computer. The first call begins with their words.

local toast = require("@ds/toast")
local locale = require("@ds/locale")
local api = require("@account/nemo")
local setup = require("@app/screens/voice_setup")

local M = {}

-- "voice", or "text" when the voice was left for later; nil once Helm is known.
local given = ui.shared("nemo.first_call", nil :: string?)
local begun = ui.state("nemo_first_call_begun", false)
local owed = ui.state("nemo_first_call_owed", false)
local shown = ui.state("nemo_first_call_toast", nil :: number?)

local function put_away()
	local id = shown:peek()
	if id then
		shown:set(nil)
		toast.dismiss(id)
	end
end

-- On its way, for Nemo's page to say so.
function M.coming(): boolean
	return owed:get() and setup.phase:get() == "downloading"
end
M.part = setup.part

function M.answered()
	if owed:peek() then
		owed:set(false)
		put_away()
		api.speech("greet", { language = string.sub(tostring(ui.locale.current), 1, 2) }):after(function() end, function() end)
	end
end

ui.effect(function()
	local how = given:get()
	if not how or begun:peek() then
		return
	end
	ui.after(0, function()
		begun:set(true)
		if how == "voice" then
			setup.wanted:set(true)
			owed:set(true)
			setup.refresh()
		end
		(require("@app/screens/chat/nemo") :: any).open()
	end)
end)

ui.effect(function()
	if not owed:get() then
		return
	end
	local phase = setup.phase:get()
	ui.after(0, function()
		put_away()
		if phase == "ready" then
			shown:set(toast.show {
				key = "nemo-rings",
				duration = 0,
				title = locale.s("shell.nemo.first_call.rings"),
				body = locale.s("shell.nemo.first_call.rings_body"),
				action = {
					label = locale.s("shell.nemo.first_call.answer"),
					run = function()
						(require("@app/screens/shell/call") :: any).start()
					end,
				},
			})
		elseif phase == "failed" or phase == "off" then
			shown:set(toast.show {
				key = "nemo-rings",
				duration = 0,
				tone = "warning",
				title = locale.s("shell.nemo.first_call.stopped"),
				body = locale.s("shell.nemo.first_call.stopped_body"),
				action = { label = locale.s("onboarding.voice.download.again"), run = setup.begin },
			})
		end
	end)
end)

return M
