local host = require("@app/screens/settings/host")

local M = {}

local calls = ui.state("settings_stub_calls", {} :: { string })
local voice = ui.state("settings_stub_voice", { cohere = "absent", supported = true } :: any)
local refuse = ui.state("settings_stub_refuse", false)
local about_next = ui.state("settings_stub_about_next", "ok")
local function log(entry: string)
	calls:push(entry)
end

local function settled(value: any, word: string?): any
	local p = { done = true, value = if word then nil else value, error = if word then { message = word } else nil }
	function p.after(self: any, ok: ((any) -> ())?, bad: ((any) -> ())?)
		if word then
			if bad then
				bad({ message = word })
			end
		elseif ok then
			ok(value)
		end
	end
	return p
end

local function change(value: any): any
	if refuse:peek() then
		refuse:set(false)
		return settled(nil, "refused")
	end
	return settled(value)
end

local engine: { [string]: any } = {
	GetCommitCredit = { enabled = false },
	GetWorktreeSettings = {
		settings = { useCustomDirectory = false },
		defaultDirectory = "~/.helm-ade/worktrees",
		effectiveDirectory = "~/.helm-ade/worktrees",
	},
	GetTitleSettings = {},
	GetNativeSubagents = { switchable = { "claude-code" }, off = {} },
	GetCodeMode = { supported = { "codex", "muse" }, enabled = {} },
	GetZeronMcpOnly = { supported = { "claude-code", "codex", "pi" }, on = {} },
	GetBackgroundSettings = { keepRunningAfterQuit = true },
}
local banners = { desktop = true, background_only = true, agent_updates = true }

local function find(list: { any }, id: string): number?
	for i, item in list do
		if item.id == id then
			return i
		end
	end
	return nil
end

local PARAKEET_LANGUAGES = { "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "hr", "hu", "it", "lt", "lv", "mt", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "uk" }
local COHERE_LANGUAGES = { "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh" }
-- Nemo's voices, as src/speech.rs tells them.
local voices = {
	{ id = "pierre", name = "Pierre", language = "fr", manner = "low", size = 103214303, credit = "Pierre (UPMC, MaryTTS) — CC BY-SA 4.0" },
	{ id = "siwis", name = "Siwis", language = "fr", manner = "high", size = 89682446, credit = "Siwis (SIWIS, University of Edinburgh) — CC BY 4.0" },
	{ id = "john", name = "John", language = "en", manner = "low", size = 89996806, credit = "John (Bryce Beattie, LibriVox) — Public domain" },
	{ id = "alba", name = "Alba", language = "en", manner = "high", accent = "scottish", size = 89682446, credit = "Alba (CSTR, University of Edinburgh) — CC BY 4.0" },
}
-- The voice services, as src/voice_services.rs tells them.
local SERVICES = {
	{ id = "gemini", name = "Gemini", speaks = true, page = "https://aistudio.google.com/apikeys" },
	{ id = "xai", name = "xAI", speaks = true, page = "https://console.x.ai" },
	{ id = "openai", name = "OpenAI", speaks = false, page = "https://platform.openai.com/api-keys" },
	{ id = "elevenlabs", name = "ElevenLabs", speaks = true, page = "https://elevenlabs.io/app/settings/api-keys" },
}
local keys = ui.state("settings_stub_voice_keys", {} :: { [string]: boolean })
local here: { [string]: boolean } = {}
local cast: { [string]: string } = { fr = "pierre", en = "john" }
local only = ""
local answers: { [string]: (arg: any) -> any } = {
	["dictation.call"] = function(arg: any)
		local v = voice:peek()
		return settled(if arg.op == "status"
			then {
				supported = v.supported,
				models = {
					{ id = "parakeet-ultra-q8", name = "Parakeet Ultra", size = 740363168, memory = 1150000000, installed = true, present = true, marks = { "nvidia", "moondream" }, languages = PARAKEET_LANGUAGES },
					{ id = "cohere-transcribe-2-nano-q6", name = "Cohere Transcribe 2 Nano", size = 447513632, memory = 700000000, installed = false, present = false, clean = true, takes_language = true, marks = { "cohere" }, languages = COHERE_LANGUAGES },
					{ id = "cohere-transcribe-2-q6", name = "Cohere Transcribe 2", size = 1864739200, memory = 2200000000, installed = v.cohere == "installed", present = v.cohere ~= "absent", slow = true, clean = true, takes_language = true, marks = { "cohere" }, languages = COHERE_LANGUAGES },
				},
			}
			elseif arg.op == "inputs" then {}
			else nil)
	end,
	["speech.call"] = function(arg: any)
		log(`speech:{arg.op}{if arg.voice then `:{arg.voice}` else ""}`)
		if arg.op == "use" then
			cast = { fr = if arg.fr == "" then "pierre" else arg.fr, en = if arg.en == "" then "john" else arg.en }
			only = arg.speaks
		elseif arg.op == "download" or arg.op == "remove" then
			for _, v in voices do
				if v.id == arg.voice or (not arg.voice and cast[v.language] == v.id) then
					here[v.id] = arg.op == "download" or nil
				end
			end
		elseif arg.op ~= "status" then
			return settled(nil)
		end
		local list, installed = {}, true
		for _, v in voices do
			local it: any = table.clone(v)
			it.installed, it.removable = here[v.id] == true, here[v.id] == true
			it.in_use = cast[v.language] == v.id
			table.insert(list, it)
			installed = installed and (it.installed or not it.in_use or (only ~= "" and only ~= v.language))
		end
		return settled(if arg.op == "status"
			then { supported = voice:peek().supported, installed = installed, size = 167000000, credit = voices[1].credit, voices = list }
			else nil)
	end,
	["voice_services.status"] = function(): any
		local list = {}
		for _, s in SERVICES do
			local it: any = table.clone(s)
			it.key = keys:peek()[s.id] == true
			table.insert(list, it)
		end
		return settled(list)
	end,
	["voice_services.set_key"] = function(arg: any)
		log(`voice_services.set_key:{arg.service}`)
		if arg.key ~= "good-key-1" then
			return settled({ why = "key" })
		end
		local now = table.clone(keys:peek())
		now[arg.service] = true
		keys:set(now)
		return settled({ ok = true })
	end,
	["voice_services.forget"] = function(arg: any)
		local now = table.clone(keys:peek())
		now[arg.service] = nil
		keys:set(now)
		return settled(nil)
	end,
	["voice_services.voices"] = function()
		return settled({ voices = { { id = "Kore", name = "Kore" }, { id = "Puck", name = "Puck" } } })
	end,
	["voice_services.hear"] = function(arg: any)
		log(`voice_services.hear:{arg.service}:{arg.voice}`)
		return settled({ why = "quota" })
	end,
	["voice_services.use"] = function(arg: any)
		log(`voice_services.use:{arg.listen}:{arg.speak}:{arg.voice}`)
		return settled(nil)
	end,
	["settings.engine"] = function(arg: any)
		local m = arg.method
		if string.sub(m, 1, 3) == "Set" then
			local r = change(nil)
			if r.error then
				return r
			end
			local get = "Get" .. string.sub(m, 4)
			if m == "SetZeronMcpOnly" or m == "SetCodeMode" or m == "SetNativeSubagents" then
				log(`settings.engine:{m}:{arg.params.harness}:`)
			end
			if m == "SetCommitCredit" then
				engine[get] = { enabled = arg.params.enabled }
			elseif m == "SetWorktreeSettings" then
				local w = table.clone(engine[get])
				w.settings = arg.params
				engine[get] = w
			elseif m == "SetTitleSettings" or m == "SetBackgroundSettings" then
				engine[get] = arg.params
			elseif m == "SetZeronMcpOnly" then
				local cur = engine[get]
				local on = table.clone(cur.on)
				local idx = table.find(on, arg.params.harness)
				if arg.params.enabled and not idx then
					table.insert(on, arg.params.harness)
				elseif not arg.params.enabled and idx then
					table.remove(on, idx)
				end
				engine[get] = { supported = cur.supported, on = on }
			elseif m == "SetCodeMode" then
				local cur = engine[get]
				local enabled = table.clone(cur.enabled)
				local idx = table.find(enabled, arg.params.harness)
				if arg.params.enabled and not idx then
					table.insert(enabled, arg.params.harness)
				elseif not arg.params.enabled and idx then
					table.remove(enabled, idx)
				end
				engine[get] = { supported = cur.supported, enabled = enabled }
			end
			return settled(engine[get])
		end
		return settled(engine[m])
	end,
	["notifications.get"] = function()
		if refuse:peek() then
			refuse:set(false)
			return settled(nil, "failed")
		end
		return settled(table.clone(banners))
	end,
	["notifications.set"] = function(arg: any)
		local r = change(nil)
		if not r.error then
			for k, v in arg do
				banners[k] = v
			end
		end
		return r
	end,
	["agents.update"] = function()
		return settled(nil)
	end,
	["agents.set_update_policy"] = function()
		return settled(nil)
	end,
	["about.check"] = function()
		local next = about_next:peek()
		if next == "pending" then
			return { done = false, after = function() end }
		elseif next ~= "ok" then
			return settled(nil, next)
		end
		return settled({ latest = "0.2.140", available = true })
	end,
	["about.apply"] = function()
		local next = about_next:peek()
		if next == "pending" then
			return { done = false, after = function() end }
		elseif next ~= "ok" then
			return settled(nil, next)
		end
		return settled({ version = "0.2.140" })
	end,
	["fonts.list"] = function()
		return settled({
			{ family = "Fira Code", mono = true },
			{ family = "Inter", mono = false },
			{ family = "JetBrains Mono", mono = true },
			{ family = "Noto Serif", mono = false },
		})
	end,
	["wallpaper.keep"] = function(arg: any)
		local name = string.match(arg.path, "[^/]+$") or arg.path
		return settled({ path = arg.path, name = name, w = 512, h = 512 })
	end,
}

local function detail(arg: any): string
	if type(arg) == "string" then
		return arg
	elseif type(arg) == "table" then
		return arg.id or arg.method or arg.name or arg.path or ""
	elseif type(arg) == "boolean" then
		return tostring(arg)
	end
	return ""
end

local stub = host :: any
stub.call = function(name: string, arg: any?): any
	log(if detail(arg) ~= "" then `{name}:{detail(arg)}` else name)
	local answer = answers[name]
	return if answer then answer(arg) else settled(nil)
end
stub.invoke = function(name: string, arg: any?)
	log(if detail(arg) ~= "" then `{name}:{detail(arg)}` else name)
end
stub.open_files = function(_opts: any): any
	log("open_files")
	return settled({ { path = "assets/favicons/zeron.png", name = "helm-ade.png", size = 1, type = "image/png" } })
end

local agents = require("@account/agents")
local function agents_of(): any
	return {
		state = "ready",
		list = {
			{
				id = "claude-code",
				name = "Claude Code",
				mark = "claude",
				installed = true,
				can_install = true,
				enabled = true,
				version = "1.0.0",
				installing = false,
				login = "idle",
				accounts = {},
			},
		},
	}
end
local agent_stub = agents :: any
agent_stub.load = function()
	log("agents.load")
	agents.now:set(agents_of())
end
local function set_login(id: string, login: string, account: any?)
	local now = table.clone(agents.now:peek())
	local list = {}
	for _, a in now.list do
		local one = table.clone(a)
		if one.id == id then
			one.login = login
			if account then
				one.accounts = { account }
			end
		end
		table.insert(list, one)
	end
	now.list = list
	agents.now:set(now)
end
agent_stub.add_key = function(id: string, provider: string, _key: string, name: string?): any
	log(if name then `agents.add_key:{id}:{provider}:{name}` else `agents.add_key:{id}:{provider}`)
	local p = {}
	function p.after(_self: any, ok: ((any) -> ())?, _bad: ((any) -> ())?)
		if ok then
			ok(nil)
		end
	end
	return p
end
agent_stub.sign_in_to = function(id: string, provider: string)
	log(`agents.sign_in_to:{id}:{provider}`)
end
agent_stub.sign_in = function(id: string)
	log(`agents.sign_in:{id}`)
	set_login(id, "code")
end
agent_stub.cancel = function(id: string)
	log(`agents.cancel:{id}`)
	set_login(id, "idle")
end
agent_stub.complete = function(id: string, code: string)
	log(`agents.complete:{id}:{code}`)
	set_login(id, "idle", { id = "acc_1", email = "ada@example.net", plan = "Max", session = 0.2, week = 0.4, active = true })
end

local window_theme = ui.state("settings_stub_window_theme", {} :: { [string]: any })
ui.command {
	id = "settings_stub.read_theme",
	title = "Read the window's theme",
	run = function()
		local t = require("@ds/look").window_theme() or {}
		window_theme:set({
			accent = t.accent,
			keyword = t["zeron.syntax.keyword"],
			body = t["font.size.md"],
			window = t["zeron.window"],
			sans = t["font.sans"],
			mono = t["font.mono"],
			secondary = t["text.secondary"],
			tertiary = t["text.tertiary"],
			page_bg = t["zeron.inset.bg"],
			page_edge = t["zeron.inset.edge"],
			working_dot = t["zeron.status.dot.working"],
			working = t["zeron.status.working"],
			find = t["zeron.editor.match"],
			find_current = t["zeron.editor.match_current"],
			file_token = t["zeron.composer.token.file"],
			marker = t["zeron.prose.marker"],
			quote_rail = t["zeron.prose.quote_rail"],
			code_wash = t["zeron.prose.code_wash"],
			link = require("@ds/look").accented_ink,
			accented_ink = ui.theme.get("zeron.accented.ink"),
			accent_ink = ui.theme.get("accent"),
		})
	end,
}
ui.command {
	id = "settings_stub.refuse_next",
	title = "Refuse the next change",
	run = function()
		refuse:set(true)
	end,
}

require("./registry_stub")

host.notify = function(opts: any): any
	log(`notify:{opts.title}|{opts.body}`)
	return settled(nil)
end

return M
