-- The sessions' chimes, as the shipping app plays them (crates/ui shell.rs, its one session detector; crates/engine desktop_notify's `ping_since`): a chat waiting

local api = require("@account/nemo")
local host = require("@app/screens/settings/host")
local locale = require("@ds/locale")
local sessions = require("@account/sessions")
local prefs = require("@app/screens/settings/prefs")

local M = {}

type Seen = { status: string, turn: string? }

local seen = ui.state("settings_chimes_seen_turns", {} :: { [string]: Seen })

local settling = ui.state("settings_chimes_settling", {} :: { [string]: { turn: string, at: number } })

local SETTLE = 2000

local SOUND: { [string]: string } = {
	input = "request",
	failed = "attention",
	limited = "request",
	done = "done",
}

local function busy(status: string): boolean
	return status == "working" or status == "waiting" or status == "input" or status == "failed" or status == "limited"
end

local function louder(ring: string?, sound: string): string
	if ring == nil or sound == "attention" or (sound == "request" and ring == "done") then
		return sound
	end
	return ring
end

local function play(ring: string?)
	if ring and prefs.chimes(ring) then
		host.invoke("sound.play", ring)
	end
end

-- Tasks that end this close to each other share a notification.
local TOGETHER = 1200
type Banner = { title: string, body: string, tag: string, chat: string? }
local untold = ui.state("settings_banners_untold", {} :: { api.News })

local function post(it: Banner)
	host.notify({
		title = it.title,
		body = it.body,
		tag = it.tag,
		on_click = function()
			if it.chat then
				require("@app/screens/shell/route").open_session(it.chat)
			else
				require("@app/screens/chat/nemo").open()
			end
			require("@app/screens/shell/call").offer()
		end,
	}):after(function() end, function()
		-- This window can't show any: the engine may.
		local params = { source = "helm", title = it.title, body = it.body, session = it.chat }
		host.call("settings.engine", { method = "PostNotification", params = params }):after(function() end, function() end)
	end)
end
local function banner(it: Banner)
	local function by(want: any)
		if want.desktop and not (want.background_only and ui.window.active:peek()) then
			post(it)
		end
	end
	host.call("notifications.get"):after(by, function()
		by({ desktop = true, background_only = true })
	end)
end

local function name_of(it: api.News): string
	return if it.title ~= "" then it.title else locale.s("settings.notifications.news.untitled")
end
ui.effect(function()
	local news = untold:get()
	if #news == 0 then
		return
	end
	ui.after(TOGETHER, function()
		untold:set({})
		local first = news[1]
		if #news == 1 then
			banner({ title = name_of(first), body = locale.s(`settings.notifications.news.{first.kind}`), tag = `task-{first.id}`, chat = first.id })
			return
		end
		local said = {}
		for _, it in news do
			table.insert(said, `{name_of(it)}: {locale.s(`settings.notifications.news.{it.kind}`)}`)
		end
		banner({ title = locale.s("settings.notifications.news.several", { n = #news }), body = table.concat(said, "\n"), tag = "tasks" })
	end)
end)

-- Out of a call: a sound and a notification, and never a word.
local function ring_for(news: { api.News })
	local ring: string? = nil
	local all = table.clone(untold:peek())
	for _, it in news do
		ring = louder(ring, SOUND[it.kind])
		table.insert(all, it)
	end
	untold:set(all)
	play(ring)
end
local function happened(news: { api.News })
	if #news == 0 then
		return
	elseif api.line:peek().phase ~= "off" and api.voice_ready:peek() then
		api.hear_of(news)
	else
		ring_for(news)
	end
end
-- Hung up before it was said.
ui.effect(function()
	local news = api.news:get()
	if #news > 0 and api.line:get().phase == "off" then
		ui.after(0, function()
			api.news:set({})
			ring_for(news)
		end)
	end
end)

local asked = ui.state("settings_banners_asked", {} :: { [string]: boolean })
ui.effect(function()
	local before, now = asked:peek(), {}
	local new: api.Ask? = nil
	for _, ask in api.asks:get() do
		now[ask.id] = true
		new = if before[ask.id] then new else ask
	end
	asked:set(now)
	-- In a call it is asked aloud.
	if not new or (api.line:peek().phase ~= "off" and api.voice_ready:peek()) then
		return
	end
	local route = require("@app/screens/shell/route")
	if ui.window.active:peek() and route.is_nemo(route.chat:peek().session) then
		return
	end
	play("request")
	banner({ title = locale.s("settings.notifications.news.asks"), body = locale.s(`chat.nemo.ask.{new.what}`, { title = new.title }), tag = "nemo-asks" })
end)

ui.effect(function()
	local now = sessions.now:get()
	if now.state ~= "ready" then
		return
	end
	local before = seen:peek()
	local after: { [string]: Seen } = {}
	local waits = table.clone(settling:peek())
	local moved = false
	local news: { api.News } = {}
	for _, c in now.chats do
		local status = c.status or ""
		local was = before[c.id]
		after[c.id] = { status = status, turn = c.turn or (was and was.turn) }
		if busy(status) and waits[c.id] then
			waits[c.id] = nil
			moved = true
		end
		if was ~= nil then
			if was.status ~= status and status ~= "done" and SOUND[status] then
				table.insert(news, { id = c.id, title = c.title or "", kind = status :: any })
			end
			if c.turn ~= nil and c.turn ~= was.turn and c.turn_fresh ~= false and not busy(status) then
				waits[c.id] = { turn = c.turn, at = ui.now() + SETTLE }
				moved = true
			end
		end
	end
	for id in waits do
		if after[id] == nil then
			waits[id] = nil
			moved = true
		end
	end
	seen:set(after)
	if moved then
		settling:set(waits)
	end
	happened(news)
end)

local function title_of(id: string): string
	for _, c in sessions.now:peek().chats do
		if c.id == id then
			return c.title or ""
		end
	end
	return ""
end

local function stand(upto: number)
	local waits = settling:peek()
	local left = {}
	local news: { api.News } = {}
	for id, w in waits do
		if w.at <= upto then
			local now = seen:peek()[id]
			if now and now.turn == w.turn and not busy(now.status) then
				table.insert(news, { id = id, title = title_of(id), kind = "done" })
			end
		else
			left[id] = w
		end
	end
	settling:set(left)
	happened(news)
end
ui.effect(function()
	local soonest: number? = nil
	for _, w in settling:get() do
		soonest = if soonest then math.min(soonest, w.at) else w.at
	end
	if soonest then
		local upto: number = soonest
		ui.after(math.max(0, upto - ui.now()), function()
			stand(upto)
		end)
	end
end)

local VIEWPORT = "zgx-main"
local told = ui.state("settings_focus_told", nil :: boolean?)
local function tell(focused: boolean)
	told:set(focused)
	host.call("settings.engine", { method = "SetViewportFocus", params = { viewportId = VIEWPORT, focused = focused } })
		:after(function() end, function() end)
end
ui.effect(function()
	local active = ui.window.active:get()
	if active ~= told:peek() then
		tell(active)
	end
	if active then
		ui.every(20000, function()
			tell(true)
			return true
		end)
	end
end)

return M
