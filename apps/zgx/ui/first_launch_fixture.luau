-- The first launch, step by step, on a computer that has Codex and Cursor and nothing of the voice.

ui.theme.strict("warn")
local ds = require("@ds")
ds.setup()
ds.PrivateText.hidden:set(false)
require("@app/screens/language")
local agents = require("@account/agents")
local host = require("@app/screens/settings/host")
local projects = require("@account/projects")
local sessions = require("@account/sessions")
local actions = require("@app/screens/onboarding/actions") :: any

local did = ui.state("fixture_did", {} :: { string })
-- What the computer answers: "no_cpu", "no_microphone", or nothing out of the ordinary.
local trouble = ui.state("fixture_trouble", "")

local hearing = ui.shared("dictation_download", { phase = "idle" } :: any)
local speaking = ui.shared("speech_download", { phase = "idle" } :: any)
local trial = ui.shared("microphone_trial", { phase = "off", heard = false } :: any)
local levels = ui.shared("dictation_levels", {} :: { number })
local MODEL, VOICE = 740000000, 160000000
local there = ui.state("fixture_there", { model = false, voice = false })

local function settled(value: any, why: string?): any
	return {
		after = function(_, ok: (any) -> (), bad: ((any) -> ())?)
			ui.after(0, function()
				if not why then
					ok(value)
				elseif bad then
					bad({ message = why })
				end
			end)
		end,
	}
end

host.invoke = function(name: string, arg: any?)
	did:push(`{name}:{tostring(arg)}`)
end
host.call = function(name: string, arg: any?): any
	local op = `{string.gsub(name, "%.call$", "")}:{arg.op}`
	if arg.op == "status" then
		local ok = trouble:peek() ~= "no_cpu"
		return settled(if name == "speech.call"
			then { supported = ok, installed = there:peek().voice, size = VOICE, credit = "Pierre" }
			else { supported = ok, models = { { id = "ear", name = "Ear", size = MODEL, installed = there:peek().model, languages = { "fr" } } } })
	elseif arg.op == "inputs" then
		return settled({ { id = "usb", name = "USB microphone" } })
	end
	did:push(op)
	if op == "dictation:download" then
		hearing:set({ phase = "downloading", id = "ear", bytes = 0, total = MODEL })
	elseif op == "speech:download" then
		speaking:set({ phase = "downloading", bytes = 0, total = VOICE })
	elseif op == "dictation:cancel_download" then
		hearing:set({ phase = "cancelled" })
	elseif op == "speech:cancel_download" then
		speaking:set({ phase = "cancelled" })
	elseif op == "dictation:try" then
		if trouble:peek() == "no_microphone" then
			return settled(nil, "No microphone available")
		end
		levels:set({ 0.1, 0.6, 0.9, 0.4, 0.7, 0.2 })
		trial:set({ phase = "listening", heard = false })
	elseif op == "dictation:try_end" then
		trial:set({ phase = "off", heard = trial:peek().heard })
	end
	return settled(nil)
end

actions.apply_scheme = function() end

local function agent(id: string, name: string, mark: string, installed: boolean, accounts: { any }): any
	return { id = id, name = name, mark = mark, installed = installed, can_install = true, enabled = true, version = "1.0.0", installing = false, login = "idle", accounts = accounts }
end
local list = {
	agent("cursor", "Cursor", "cursor", true, {}),
	agent("codex", "Codex", "openai", true, { { id = "cx1", email = "ada@example.com", plan = "Pro", session = 0.2, week = 0.5, active = true } }),
	agent("grok", "Grok", "grok", false, {}),
	agent("claude-code", "Claude Code", "claude", false, {}),
};
(agents :: any).load = function() end;
(agents :: any).install = function(id: string)
	did:push(`install:{id}`)
end
agents.now:set({ state = "ready", list = list } :: any)

local now: any = table.clone(sessions.now:peek())
now.state, now.here, now.projects = "ready", "mac", {}
sessions.now:set(now);
(projects :: any).pick_folder = function()
	return settled(if trouble:peek() == "closed" then nil else { path = "/home/ada/menu", git = true })
end;
(projects :: any).fresh = function(name: string)
	return if name == "taken" then settled(nil, "Already exists: /home/ada/Helm/taken") else settled({ path = `/home/ada/Helm/{name}`, name = name })
end;
(projects :: any).create = function(device: string, path: string, git: boolean)
	did:push(`create:{device}:{path}:{tostring(git)}`)
	local all: any = table.clone(sessions.now:peek())
	all.projects = table.clone(all.projects)
	table.insert(all.projects, { id = path, name = string.match(path, "[^/]+$"), device = device, path = path, git = git })
	sessions.now:set(all)
	return settled(path)
end

return require("@app/screens/onboarding")()
