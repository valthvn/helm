-- All the voice needs on this computer: the model that listens (src/dictation.rs) and Nemo's voice (src/speech.rs), fetched as one. A download goes on when its window closes, and picks up where it stopped.

local api = require("@account/nemo")
local host = require("@app/screens/settings/host")
local prefs = require("@app/screens/settings/prefs")

local M = {}

export type Phase = "looking" | "unsupported" | "off" | "downloading" | "failed" | "ready"

local model = ui.state("voice_setup_model", nil :: any)
local voice = ui.state("voice_setup_voice", nil :: any)
-- What src/speech.rs says of Nemo's voices.
M.voice = voice
local supported = ui.state("voice_setup_supported", true)
local refused = ui.state("voice_setup_refused", nil :: string?)
-- The person asked for the voice: it is turned on once it is there.
M.wanted = ui.state("voice_setup_wanted", false)

local hearing = ui.shared("dictation_download", { phase = "idle" } :: any)
local speaking = api.voice_download

local function words_of(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

local function pick(list: { any }): any?
	for _, m in list do
		if m.id == prefs.dictation_model:peek() then
			return m
		end
	end
	for _, m in list do
		if m.installed then
			return m
		end
	end
	return list[1]
end

function M.refresh_voice()
	host.call("speech.call", { op = "status" }):after(function(s: any)
		if type(s) == "table" then
			voice:set(s)
			api.voice_ready:set(s.installed == true)
		end
	end, function(err: any)
		refused:set(words_of(err))
	end)
end
-- The services one may have a key for (src/voice_services.rs).
M.services = ui.state("voice_setup_services", {} :: { any })
function M.service(id: string): any?
	for _, s in M.services:get() do
		if s.id == id then
			return s
		end
	end
	return nil
end
local function use_services(listen: string, speak: string, who: string)
	host.call("voice_services.use", { listen = listen, speak = speak, voice = who }):after(function()
		if voice:peek() then
			M.refresh_voice()
		end
	end, function() end)
end
function M.refresh_services()
	host.call("voice_services.status"):after(function(list: any)
		M.services:set(if type(list) == "table" then list else {})
		-- A key that is gone gives the voice back to this computer.
		for _, s in M.services:peek() do
			for _, chosen in { prefs.voice_listen, prefs.voice_speak } do
				if not s.key and chosen:peek() == s.id then
					chosen:set("")
				end
			end
		end
		-- A new key is taken up at once.
		local speak = prefs.voice_speak:peek()
		local voices = prefs.service_voices[speak]
		use_services(prefs.voice_listen:peek(), speak, if voices then voices:peek() else "")
	end, function() end)
end
function M.refresh()
	host.call("dictation.call", { op = "status" }):after(function(s: any)
		if type(s) == "table" then
			ui.batch(function()
				model:set(pick(s.models or {}))
				supported:set(s.supported ~= false)
			end)
		end
	end, function(err: any)
		refused:set(words_of(err))
	end)
	M.refresh_voice()
end

local function has_model(): boolean
	local m, d = model:get(), hearing:get()
	return prefs.voice_listen:get() ~= "" or m ~= nil and (m.installed or (d.phase == "ready" and d.id == m.id))
end
local function has_voice(): boolean
	local v = voice:get()
	return v ~= nil and (v.installed or (speaking:get().phase == "ready" and speaking:get().voice == nil))
end

M.phase = ui.computed(function(): Phase
	local m, v = model:get(), voice:get()
	if not m or not v then
		return if refused:get() then "failed" else "looking"
	elseif (not supported:get() and prefs.voice_listen:get() == "") or not v.supported then
		return "unsupported"
	end
	local heard, said = has_model(), has_voice()
	if heard and said then
		return "ready"
	elseif hearing:get().phase == "downloading" or speaking:get().phase == "downloading" then
		return "downloading"
	elseif refused:get() or (not heard and hearing:get().phase == "download_failed") or (not said and speaking:get().phase == "failed") then
		return "failed"
	end
	return "off"
end)

function M.error(): string?
	return refused:get() or hearing:get().error or speaking:get().error
end

-- What is there, and what it all weighs.
function M.bytes(): (number, number)
	local m, v = model:get(), voice:get()
	if not m or not v then
		return 0, 0
	end
	local got = if has_model() then m.size elseif hearing:get().phase == "downloading" then hearing:get().bytes or 0 else 0
	got += if has_voice() then v.size elseif speaking:get().phase == "downloading" then speaking:get().bytes or 0 else 0
	return got, m.size + v.size
end
function M.part(): number
	local got, all = M.bytes()
	return if all > 0 then math.clamp(got / all, 0, 1) else 0
end
function M.credit(): string?
	local v = voice:get()
	return if v and v.credit ~= "" then v.credit else nil
end

function M.begin()
	M.wanted:set(true)
	refused:set(nil)
	local m, v = model:peek(), voice:peek()
	if not m or not v then
		M.refresh()
		return
	end
	local function no(err: any)
		refused:set(words_of(err))
	end
	if not m.installed and prefs.voice_listen:peek() == "" and hearing:peek().phase ~= "downloading" then
		host.call("dictation.call", { op = "download", model = m.id }):after(function() end, no)
	end
	if not v.installed and speaking:peek().phase ~= "downloading" then
		host.call("speech.call", { op = "download" }):after(function() end, no)
	end
end
function M.cancel()
	M.wanted:set(false)
	for _, call in { "dictation.call", "speech.call" } do
		host.call(call, { op = "cancel_download" }):after(function() end, function() end)
	end
end

local was = { hearing:peek().phase, speaking:peek().phase }
ui.effect(function()
	local now = { hearing:get().phase, speaking:get().phase }
	local ended = (was[1] == "downloading" and now[1] ~= was[1]) or (was[2] == "downloading" and now[2] ~= was[2])
	was = now
	if ended then
		M.refresh()
	end
end)
ui.effect(function()
	if M.wanted:get() and M.phase:get() == "ready" then
		local m = model:peek()
		prefs.dictation_model:set(m.id)
		prefs.dictation:set(true)
	end
end)

ui.effect(function()
	local chosen = { op = "use", speaks = prefs.nemo_speaks:get(), fr = prefs.nemo_voices.fr:get(), en = prefs.nemo_voices.en:get() }
	-- A window without a voice has nothing to tell.
	pcall(function()
		host.call("speech.call", chosen):after(function()
			if voice:peek() then
				M.refresh_voice()
			end
		end, function() end)
	end)
end)

ui.effect(function()
	local listen, speak = prefs.voice_listen:get(), prefs.voice_speak:get()
	local voices = prefs.service_voices[speak]
	pcall(use_services, listen, speak, if voices then voices:get() else "")
end)

-- The microphones, the one chosen kept in the list when it is unplugged.
local inputs = ui.state("voice_setup_inputs", {} :: { any })
function M.find_microphones()
	host.call("dictation.call", { op = "inputs" }):after(function(list: any)
		inputs:set(if type(list) == "table" then list else {})
	end, function() end)
end
function M.microphones(): { any }
	local saved = prefs.dictation_input:get()
	local options = { { value = "system", label = ui.t("settings.voice.system_default"):get() } }
	local listed = saved == "system"
	for _, d in inputs:get() do
		table.insert(options, { value = d.id, label = d.name })
		listed = listed or d.id == saved
	end
	if not listed then
		table.insert(options, { value = saved, label = ui.t("settings.voice.disconnected"):get() })
	end
	return options
end

return M
