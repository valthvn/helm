ui.theme.strict("warn")
local ds = require("@ds")
-- Closed until a test opens it, or asks for the default (main_screen.test.luau).
require("@app/screens/settings/prefs").open_panel_with_task:set(false)
ds.setup()
ds.PrivateText.hidden:set(false)
local sessions = require("@account/sessions")
require("@app/screens/shell/route").launched:set(true)
require("@app/screens/shell/activity").on:set(false)
local sidebar_options = require("@app/screens/shell/sidebar").options
sidebar_options.organize:set("project")
sidebar_options.details.empty_projects:set(true)
local actions = require("@screens/onboarding/actions")
local store = require("@app/screens/chat/store")
local lanes = require("@app/screens/chat/lanes")
local split_lanes = ui.state("split_lanes", {} :: { [string]: string })
local fixture_chats = ui.shared("fixture.chats", {} :: { [string]: any })
local fixture_bot_chats = ui.shared("fixture.bot_chats", {} :: { [string]: any })
local open_chat = ui.state("fixture_open_chat", "")
local function project(view: any, id: string, lane: boolean)
	local c = fixture_bot_chats:peek()[id] or fixture_chats:peek()[id]
	if not c then
		if lane then
			local first = view.messages:peek()[1]
			if not (first and first.id == `{id}-m`) then
				view.messages:set({ { id = `{id}-m`, role = "assistant", text = `This is {id}` } })
			end
		end
		return
	end
	view.messages:set(c.messages or { { id = `{id}-m`, role = "assistant", text = `This is {id}` } })
	view.draft:set(c.draft or { id = "", text = "" })
	view.session:set(c.session)
end
local stub_lanes = lanes :: any
stub_lanes.watch = function(slot: string, id: string?)
	split_lanes:set_key(slot, id)
	if id then
		project(lanes.view(slot), id, true)
	end
end
local function open_store(id: string?)
	open_chat:set(id or "")
	if id then
		project(store, id, false)
	end
end
ui.effect(function()
	fixture_chats:get()
	fixture_bot_chats:get()
	for slot, id in split_lanes:peek() do
		if id then
			project(lanes.view(slot), id, true)
		end
	end
	local id = open_chat:peek()
	if id ~= "" then
		project(store, id, false)
	end
end)
local function answered(value: any): any
	return {
		after = function(_, ok: (any) -> ())
			ui.after(0, function()
				ok(value)
			end)
		end,
	}
end
local tapi = require("@app/screens/panel/terminal_api") :: any
local terms = ui.state("fixture_terms", 0)
local term_sessions: { [string]: any } = {}
tapi.start = function(_target: any): any
	terms:add(1)
	return answered({ command = `bridge term-{terms:peek()}`, claim = `claim-{terms:peek()}` })
end
tapi.claimed = function(claim: string): any
	return answered(`term-{string.match(claim, "%d+")}`)
end
tapi.command = function(id: string): any
	return answered(`bridge {id}`)
end
tapi.status = function(): any
	return answered({ busy = false, exited = false })
end
tapi.close = function(): any
	return answered(nil)
end
tapi.write = function(): any
	return answered(nil)
end
tapi.term = function(key: string, options: any?): any
	local s = term_sessions[key]
	if not s and options then
		s = { title = nil, close = function()
			term_sessions[key] = nil
		end, focus = function() end }
		term_sessions[key] = s
	end
	return s
end
tapi.view = function(props: any): Node
	return ui.column { grow = 1, label = "Terminal", ui.text { `terminal {props.label}`, literal = true } }
end
local files_handled = ui.state("fixture_show_files_handled", nil :: boolean?)
ui.command {
	id = "fixture.quotas",
	title = "Quotas",
	run = function()
		ui.shared("agents.on_device", {} :: any):set({
			[""] = {
				["claude-code"] = {
					{ id = "c", email = "a@example.test", plan = "Max", active = true, windows = { { label = "5 hours", used = 0.62 }, { label = "Week", used = 0.4 } } },
				},
				codex = {
					{ id = "x", email = "b@example.test", plan = "Plus", active = true, windows = { { label = "5 hours", used = 0.85 } } },
					{ id = "y", email = "c@example.test", plan = "Plus", active = false, windows = { { label = "5 hours", used = 0 } } },
				},
			},
		})
	end,
}
ui.command {
	id = "fixture.show_files",
	title = "Show Files",
	run = function()
		files_handled:set(require("@app/screens/panel").show_files())
	end,
}
require("./settings_stub")

local stub_actions = actions :: any
stub_actions.apply_scheme = function() end
for _, scheme in { "light", "dark" } do
	ui.command {
		id = `fixture.{scheme}`,
		title = `Fixture: {scheme}`,
		menu = "Fixture",
		run = function()
			ui.theme.follow_system(false)
			ui.theme.current:set(`zeron-{scheme}`)
		end,
	}
end
local appearance = require("@app/screens/shell/appearance")
appearance.wallpaper:set("none")
ui.command {
	id = "fixture.wallpaper",
	title = "Fixture: a wallpaper",
	menu = "Fixture",
	run = function()
		appearance.image:set({ path = "/fixture/wallpaper.png", name = "wallpaper.png", w = 1600, h = 1000, x = 0.5, y = 0.5, zoom = 1 })
		appearance.choose("image")
	end,
}
local files_api = require("@app/screens/files/api") :: any
local function settle(value: any): any
	return {
		after = function(_, ok: (any) -> ())
			ui.after(0, function()
				ok(value)
			end)
		end,
	}
end
local README = { name = "README.md", path = "README.md", dir = false, kind = "file", size = 7, ignored = false, readonly = false, rev = "r1" }
for name, f in files_api do
	if type(f) == "function" then
		files_api[name] = function()
			return settle(nil)
		end
	end
end
files_api.list = function(): any
	return settle({ checkout = "c1", can_move = false, can_delete = false, truncated = false, entries = { README } })
end
files_api.read = function(): any
	return settle({ text = "# Atlas", rev = "r1", kind = "text" })
end
files_api.watch = function(): any
	return settle(nil)
end
files_api.unwatch = function() end
files_api.search_content = function(): any
	return settle({
		matches = { { path = "README.md", line = 1, column = 3, text = "# Atlas", ranges = { { from = 2, to = 7 } } } },
		truncated = false,
		indexing = false,
	})
end
files_api.search = function(): any
	return settle({
		{ path = "README.md", dir = false },
		{ path = "docs/GUIDE.md", dir = false },
		{ path = "docs", dir = true },
	})
end
local chat_store = store :: any
for name, f in chat_store do
	if type(f) == "function" and name ~= "new_id" then
		chat_store[name] = function() end
	end
end
chat_store.open = open_store
local sent = ui.state("fixture_sent", {} :: { any })
chat_store.send = function(req: any): any
	local now = table.clone(sent:peek())
	table.insert(now, req)
	sent:set(now)
	return {
		after = function(_, ok: (any) -> ())
			ui.after(0, function()
				ok(nil)
			end)
		end,
	}
end
store.catalog:set({
	state = "ready",
	harnesses = { { id = "claude-code", label = "Claude", mark = "claude" } },
	models = {
		{ value = "opus", label = "Opus", harness = "claude-code" },
		{ value = "claude-code/opus-next", label = "Opus Next", harness = "claude-code" },
		{ value = "claude-code/sonnet", label = "Sonnet", harness = "claude-code" },
	},
} :: any)

local HOUR = 3600
local DAY = 24 * HOUR
local NOW = os.time()

ui.shared("agent_icons", {} :: { [string]: string }):set({
	["acp.factory-droid"] = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 1l2 5 5 2-5 2-2 5-2-5-5-2 5-2z"/></svg>',
})

local model = {
	here = "mac",
	devices = {
		{ id = "mac", name = "MacBook Pro", platform = "macos", here = true },
		{ id = "box", name = "devbox", platform = "linux", here = false },
	} :: { any },
	projects = {
		{ id = "atlas", name = "Atlas", device = "mac", path = "/work/atlas", git = true },
		{ id = "borealis", name = "Borealis", device = "box", path = "/srv/borealis", git = true },
	},
	chats = {
		{ id = "a1", title = "Fix the build", project = "atlas", device = "mac", branch = "fix/build", status = "working", updated = NOW - 60, created = NOW - 2 * HOUR, agent = "claude" },
		{ id = "a2", title = "Write the docs", project = "atlas", device = "mac", branch = "docs", updated = NOW - HOUR, created = NOW - 3 * HOUR, agent = "openai", harness = "codex", harness_session = "th 7/a", cwd = "/work/.copies/docs" },
		{ id = "a3", title = "Tidy the tests", project = "atlas", device = "mac", updated = NOW - 2 * HOUR, created = NOW - 5 * HOUR, agent = "claude" },
		{ id = "b1", title = "Ship the release", project = "borealis", device = "box", status = "input", updated = NOW - 3 * HOUR, created = NOW - 6 * HOUR, agent = "claude" },
		{ id = "b2", title = "Answer the review", project = "borealis", device = "box", updated = NOW - 24 * HOUR, created = NOW - 30 * HOUR, agent = "cursor" },
	} :: { any },
	archived = {
		{ id = "z1", title = "Old experiment", project = "atlas", device = "mac", updated = NOW - 48 * HOUR, created = NOW - 50 * HOUR, agent = "claude" },
	} :: { any },
	places = { pinned = {}, sections = {} } :: any,
}

local unheard = false
local no_engine = false
local function publish()
	local chats = {}
	for _, c in model.chats do
		table.insert(chats, table.clone(c))
	end
	local archived = {}
	for _, c in model.archived do
		table.insert(archived, table.clone(c))
	end
	local sections = {}
	for _, s in model.places.sections do
		table.insert(sections, { id = s.id, name = s.name, sessions = table.clone(s.sessions), collapsed = s.collapsed == true })
	end
	sessions.now:set({
		state = if no_engine then "offline" elseif unheard then "loading" else "ready",
		here = model.here,
		devices = model.devices,
		projects = model.projects,
		chats = chats,
		archived = archived,
		places = { pinned = table.clone(model.places.pinned), sections = sections },
		places_ready = true,
		children = (model :: any).children,
	} :: any)
end

local function find(id: string): any
	for _, c in model.chats do
		if c.id == id then
			return c
		end
	end
	return nil
end

local said: { string } = {}
local calls = ui.state("calls", "")
local function note(what: string)
	table.insert(said, what)
	calls:set(table.concat(said, ","))
end

-- Bots: three samples, with their conversations, Routines and memory, until "fixture.bots" is run.
local bots_api = require("@account/bots") :: any
bots_api.now:set({ state = "ready", bots = {}, routines = {} })
local bot_serial = 10
local bot_routine_serial = 10
local bot_error: string? = nil
local bot_memory: { [string]: { string } } = {}
local first_requests: { [string]: string } = {
	a1 = "Fix the build and keep the checkout tidy.",
	a2 = "Write the docs for the new release.",
	a3 = "Tidy the tests and leave the suite fast.",
}

local function bot_failed(word: string): any
	return {
		after = function(_, _ok: any, bad: any)
			ui.after(0, function()
				if bad then
					bad({ message = word })
				end
			end)
		end,
	}
end

local function bot_snapshot(): any
	return table.clone(bots_api.now:peek())
end

local function bot_put(change: { [string]: any })
	local now = bot_snapshot()
	for k, v in change do
		now[k] = v
	end
	bots_api.now:set(now)
end

local function bot_find(id: string): any?
	for _, bot in bots_api.now:peek().bots do
		if bot.id == id then
			return bot
		end
	end
	return nil
end

local function routine_find(id: string): any?
	for _, routine in bots_api.now:peek().routines do
		if routine.id == id then
			return routine
		end
	end
	return nil
end

local function next_routine_at(when: any): number
	local now = os.time()
	if when.kind == "every" then
		return now + math.max(tonumber(when.minutes) or 5, 5) * 60
	end
	local d = os.date("*t", now) :: any
	local as_utc = os.time({ year = d.year, month = d.month, day = d.day, hour = tonumber(when.hour) or 8, min = tonumber(when.minute) or 0, sec = 0 })
	local offset = os.time(os.date("*t", as_utc) :: any) - as_utc
	local at = as_utc - offset
	return if at <= now then at + 86400 else at
end

local function local_time(fields: { [string]: number }): number
	local as_utc = os.time(fields :: any)
	local offset = os.time(os.date("*t", as_utc) :: any) - as_utc
	local guess = as_utc - offset
	return as_utc - (os.time(os.date("*t", guess) :: any) - guess)
end

local function bot_chat(chat_id: string, harness: string?, model: string?, project: string?)
	return {
		messages = {},
		session = {
			id = chat_id,
			state = "ready",
			device = "mac",
			project = project,
			harness = harness,
			model = if model then `{harness or "claude-code"}/{string.match(model, "^[^/]+/(.*)$") or model}` else nil,
			model_label = if model then string.match(model, "^[^/]+/(.*)$") or model else nil,
		},
	}
end

local function sample_bots()
	local now = os.time()
	local d = os.date("*t", now) :: any
	local eight = local_time({ year = d.year, month = d.month, day = d.day, hour = 8, min = 0, sec = 0 })
	local list = {
		{
			id = "veille",
			name = "Veille technique",
			face = "veille",
			mission = "Me dire ce qui change dans les outils que j’utilise.",
			project_id = "atlas",
			harness = "claude-code",
			model = "sonnet",
			reasoning = "low",
			chat_id = "bot-veille",
			paused = false,
			created_at = now - DAY,
			state = nil,
			unread = 0,
			next_at = now + 2 * HOUR,
			preview = "3 nouveautés utiles ce matin",
		},
		{
			id = "relecture",
			name = "Relecture des PR",
			face = "relecture",
			mission = "Relire les pull requests ouvertes et dire ce qui bloque.",
			project_id = "atlas",
			harness = "claude-code",
			model = "opus",
			chat_id = "bot-relecture",
			paused = false,
			created_at = now - DAY,
			state = "working",
			unread = 0,
			next_at = now + HOUR,
			preview = "Relit la PR 84, 2 fichiers sur 6",
		},
		{
			id = "courrier",
			name = "Courrier",
			face = "courrier",
			mission = "Trier le courrier et préparer les réponses.",
			project_id = nil,
			harness = "claude-code",
			model = "sonnet",
			chat_id = "bot-courrier",
			paused = false,
			created_at = now - DAY,
			state = "waiting",
			unread = 2,
			next_at = now + 3 * HOUR,
			preview = "2 brouillons attendent ton accord",
		},
	}
	bots_api.now:set({
		state = "ready",
		bots = list,
		routines = {
			{
				id = "r-veille",
				bot_id = "veille",
				instruction = "Résumé du matin",
				when = { kind = "weekly", weekdays = { "mon", "tue", "wed", "thu", "fri", "sat", "sun" }, hour = 8, minute = 0 },
				enabled = true,
				next_at = now + 2 * HOUR,
				last_run = { at = now - DAY, outcome = "foundSomething" },
			},
			{
				id = "r-relecture",
				bot_id = "relecture",
				instruction = "Relire les PR ouvertes",
				when = { kind = "every", minutes = 30 },
				enabled = true,
				next_at = now + HOUR,
				last_run = nil,
			},
			{
				id = "r-courrier",
				bot_id = "courrier",
				instruction = "Trier le courrier",
				when = { kind = "weekly", weekdays = { "mon", "wed", "fri" }, hour = 9, minute = 0 },
				enabled = true,
				next_at = now + 3 * HOUR,
				last_run = { at = now - HOUR, outcome = "waitingForPerson" },
			},
		},
	})
	bot_memory = {
		veille = { "Ne plus parler de Codex", "Préfère les résumés courts", "Veut les sources", "Pas de bruit le week-end" },
		relecture = { "Toujours relire les migrations" },
		courrier = { "Répondre en français le matin" },
	}
	fixture_bot_chats:set_key("bot-veille", {
		messages = {
			{ id = "bv-routine", role = "user", text = "[Helm routine] Résume la veille du matin.", at_seconds = eight, at = "Today, 8:00" },
			{
				id = "bv-reply",
				role = "assistant",
				text = "Trois nouveautés te concernent ce matin.\n\n(nothing new)",
				blocks = { { id = "bv-t", kind = "text", text = "Trois nouveautés te concernent ce matin.\n\n(nothing new)" } },
				at_seconds = eight + 60,
			},
		},
		session = {
			id = "bot-veille",
			state = "ready",
			device = "mac",
			project = "atlas",
			harness = "claude-code",
			model = "claude-code/sonnet",
			model_label = "Sonnet",
			cwd = "/work/atlas",
		},
	})
	fixture_bot_chats:set_key("bot-relecture", bot_chat("bot-relecture", "claude-code", "opus", "atlas"))
	fixture_bot_chats:set_key("bot-courrier", {
		messages = {
			{
				id = "bc-reply",
				role = "assistant",
				text = "Deux brouillons attendent ton accord.",
				marker = "waiting",
				blocks = { { id = "bc-t", kind = "text", text = "Deux brouillons attendent ton accord." } },
				at_seconds = now - HOUR,
			},
		},
		session = bot_chat("bot-courrier", "claude-code", "sonnet").session,
	})
end

bots_api.create = function(req: any): any
	if bot_error then
		return bot_failed(bot_error)
	end
	bot_serial += 1
	local id = `b{bot_serial}`
	local chat_id = `bot-{id}`
	local harness = req.harness or "claude-code"
	local now = os.time()
	local bot = {
		id = id,
		name = req.name,
		face = req.face or "veille",
		mission = req.mission,
		project_id = req.project_id,
		harness = harness,
		model = req.model,
		reasoning = req.reasoning,
		chat_id = chat_id,
		paused = false,
		created_at = now,
		state = nil,
		unread = 0,
		next_at = nil,
		preview = req.mission,
	}
	local now_bots = table.clone(bots_api.now:peek().bots)
	table.insert(now_bots, bot)
	bot_put({ bots = now_bots })
	fixture_bot_chats:set_key(chat_id, bot_chat(chat_id, harness, req.model, req.project_id))
	note(`bots:create:{bot.name}:{bot.face}:{bot.project_id or "none"}:{harness}:{bot.model or ""}`)
	return settle(bot)
end

bots_api.change = function(bot_id: string, req: any): any
	local now_bots = {}
	local changed: any = nil
	for _, bot in bots_api.now:peek().bots do
		if bot.id == bot_id then
			bot = table.clone(bot)
			for _, key in { "name", "face", "mission", "project_id", "harness", "model", "reasoning" } do
				bot[key] = req[key]
			end
			changed = bot
		end
		table.insert(now_bots, bot)
	end
	if not changed then
		return bot_failed("no such Bot")
	end
	bot_put({ bots = now_bots })
	note(`bots:change:{changed.name}:{changed.face}:{changed.harness}:{changed.model or ""}`)
	return settle(changed)
end

bots_api.set_paused = function(bot_id: string, paused: boolean): any
	local now_bots = {}
	local changed: any = nil
	for _, bot in bots_api.now:peek().bots do
		if bot.id == bot_id then
			bot = table.clone(bot)
			bot.paused = paused
			changed = bot
		end
		table.insert(now_bots, bot)
	end
	if not changed then
		return bot_failed("no such Bot")
	end
	bot_put({ bots = now_bots })
	note(`bots:pause:{bot_id}:{tostring(paused)}`)
	return settle(changed)
end

bots_api.delete = function(bot_id: string): any
	local now = bot_snapshot()
	local kept = {}
	local chat_id: string? = nil
	for _, bot in now.bots do
		if bot.id == bot_id then
			chat_id = bot.chat_id
		else
			table.insert(kept, bot)
		end
	end
	local routines = {}
	for _, routine in now.routines do
		if routine.bot_id ~= bot_id then
			table.insert(routines, routine)
		end
	end
	bot_put({ bots = kept, routines = routines })
	if chat_id then
		fixture_bot_chats:set_key(chat_id, nil)
	end
	note(`bots:delete:{bot_id}`)
	return settle(nil)
end

bots_api.add_routine = function(bot_id: string, instruction: string, when: any, enabled: boolean): any
	bot_routine_serial += 1
	local routine = {
		id = `r{bot_routine_serial}`,
		bot_id = bot_id,
		instruction = instruction,
		when = when,
		enabled = enabled,
		next_at = next_routine_at(when),
		last_run = nil,
	}
	local list = table.clone(bots_api.now:peek().routines)
	table.insert(list, routine)
	bot_put({ routines = list })
	note(`bots:routine:add:{bot_id}:{instruction}`)
	return settle(routine)
end

bots_api.change_routine = function(routine_id: string, instruction: string, when: any): any
	local list = {}
	local changed: any = nil
	for _, routine in bots_api.now:peek().routines do
		if routine.id == routine_id then
			routine = table.clone(routine)
			routine.instruction = instruction
			routine.when = when
			routine.next_at = next_routine_at(when)
			changed = routine
		end
		table.insert(list, routine)
	end
	if not changed then
		return bot_failed("no such Routine")
	end
	bot_put({ routines = list })
	note(`bots:routine:change:{changed.id}:{instruction}`)
	return settle(changed)
end

bots_api.set_routine_enabled = function(routine_id: string, enabled: boolean): any
	local list = {}
	local changed: any = nil
	for _, routine in bots_api.now:peek().routines do
		if routine.id == routine_id then
			routine = table.clone(routine)
			routine.enabled = enabled
			changed = routine
		end
		table.insert(list, routine)
	end
	if not changed then
		return bot_failed("no such Routine")
	end
	bot_put({ routines = list })
	note(`bots:routine:enabled:{routine_id}:{tostring(enabled)}`)
	return settle(changed)
end

bots_api.delete_routine = function(routine_id: string): any
	local list = {}
	for _, routine in bots_api.now:peek().routines do
		if routine.id ~= routine_id then
			table.insert(list, routine)
		end
	end
	bot_put({ routines = list })
	note(`bots:routine:delete:{routine_id}`)
	return settle(nil)
end

bots_api.run_now = function(routine_id: string): any
	local routine = routine_find(routine_id)
	if not routine then
		return bot_failed("no such Routine")
	end
	if not routine.enabled then
		return bot_failed("Enable this Routine before running it")
	end
	local bot = bot_find(routine.bot_id)
	if bot and bot.paused then
		return bot_failed("Resume this Bot before running its Routine")
	end
	if bot then
		local list = {}
		for _, one in bots_api.now:peek().bots do
			if one.id == bot.id then
				one = table.clone(one)
				one.state = "working"
			end
			table.insert(list, one)
		end
		bot_put({ bots = list })
	end
	note(`bots:routine:run:{routine_id}`)
	return settle(routine)
end

bots_api.memory = function(bot_id: string, forget: string?): any
	local lines = table.clone(bot_memory[bot_id] or {})
	if forget then
		local kept = {}
		for _, line in lines do
			if line ~= forget then
				table.insert(kept, line)
			end
		end
		lines = kept
		bot_memory[bot_id] = lines
	end
	note(if forget then `bots:memory:forget:{bot_id}:{forget}` else `bots:memory:read:{bot_id}`)
	return settle({ lines = table.clone(lines) })
end

bots_api.task_request = function(chat_id: string): any
	local c = find(chat_id)
	return settle(first_requests[chat_id] or (c and c.title) or "")
end

ui.command {
	id = "fixture.bots",
	title = "Fixture: three Bots",
	menu = "Fixture",
	run = sample_bots,
}
ui.command {
	id = "fixture.bots_many",
	title = "Fixture: twelve Bots",
	menu = "Fixture",
	run = function()
		local now = os.time()
		local list = table.clone(bots_api.now:peek().bots)
		for i = #list + 1, 12 do
			table.insert(list, {
				id = `many{i}`,
				name = `Bot {i}`,
				face = ({ "atelier", "guet", "chronique", "sentinelle", "messager" })[(i - 1) % 5 + 1],
				mission = "Faire un travail qui revient.",
				project_id = "atlas",
				harness = "claude-code",
				model = "sonnet",
				chat_id = `bot-many{i}`,
				paused = false,
				created_at = now,
				state = nil,
				unread = 0,
				next_at = now + HOUR,
				preview = "Rien de neuf",
			})
		end
		bot_put({ bots = list })
	end,
}
ui.command {
	id = "fixture.bot_error",
	title = "Fixture: the engine refuses a Bot",
	run = function()
		bot_error = "The engine refused this Bot"
	end,
}
ui.command {
	id = "fixture.bot_preview_kinds",
	title = "Fixture: Bot preview kinds",
	run = function()
		local list = {}
		for _, bot in bots_api.now:peek().bots do
			bot = table.clone(bot)
			bot.preview = nil
			bot.preview_kind = ({ veille = "nothing_new", relecture = "routine", courrier = "waiting" })[bot.id]
			table.insert(list, bot)
		end
		bot_put({ bots = list })
	end,
}
ui.command {
	id = "fixture.bot_ok",
	title = "Fixture: the engine accepts Bots again",
	run = function()
		bot_error = nil
	end,
}

chat_store.interrupt = function(id: string)
	note(`interrupt:{id}`)
end

local holding = false
local held: any = nil
local stub = sessions :: any
stub.place = function(p: any)
	local before = model.places
	local same = #before.pinned == #p.pinned and #before.sections == #p.sections
	if same then
		for i, id in p.pinned do
			same = same and before.pinned[i] == id
		end
		for i, s in p.sections do
			local o = before.sections[i]
			same = same and o ~= nil and o.id == s.id and o.name == s.name and #o.sessions == #s.sessions
		end
	end
	if same then
		return
	end
	note(`place:{table.concat(p.pinned, "+")}`)
	if holding then
		held = p
		return
	end
	for _, s in p.sections do
		for _, o in before.sections do
			if o.id == s.id then
				s.collapsed = o.collapsed
			end
		end
	end
	model.places = p
	publish()
end
stub.archive = function(id: string)
	note(`archive:{id}`)
	for i, c in model.chats do
		if c.id == id then
			table.insert(model.archived, 1, table.remove(model.chats, i))
			break
		end
	end
	publish()
end
stub.unarchive = function(id: string)
	note(`unarchive:{id}`)
	for i, c in model.archived do
		if c.id == id then
			table.insert(model.chats, table.remove(model.archived, i))
			break
		end
	end
	publish()
end
local refused: { [string]: boolean } = {}
stub.delete = function(id: string): any
	note(`delete:{id}`)
	if refused[id] then
		return {
			after = function(_, _ok: any, failed: any)
				if failed then
					failed("refused")
				end
			end,
		}
	end
	for _, list in { model.chats, model.archived } do
		for i, c in list do
			if c.id == id then
				table.remove(list, i)
				break
			end
		end
	end
	publish()
	return {
		after = function(_, ok: any)
			if ok then
				ok(nil)
			end
		end,
	}
end
stub.deleted_with = function(id: string): any
	return settle(((model :: any).deleted_with or {})[id] or { subagents = 0, sides = 0 })
end
-- A task's own work: a2 has some to keep, and what Keep answers is set by the "fixture.keep_*" commands.
local works: { [string]: any } = { a2 = { isolated = true, into = "main", files = 3, additions = 42, deletions = 7 } }
local keep_answer: any = { status = "kept", into = "main", files = {} }
stub.task_work = function(id: string): any
	return settle(works[id] or { isolated = false, files = 0, additions = 0, deletions = 0 })
end
-- The task a2 out of quota: "fixture.quota_out", "fixture.quota_unknown" when Helm knows neither when it is back nor what else is left.
local pause: any = nil
stub.paused_task = function(id: string): any
	return settle(if id == "a2" then pause else nil)
end
local function set_status(id: string, status: string?)
	for _, c in model.chats do
		if c.id == id then
			c.status = status
		end
	end
	publish()
end
stub.continue_task = function(id: string, when: string, harness: string?): any
	note(`continue:{id}:{when}:{harness or ""}`)
	if when == "now" then
		pause = nil
		set_status(id, "working")
	else
		pause = table.clone(pause)
		pause.waits_until = if when == "later" then pause.back_at else nil
	end
	return settle(pause)
end
for name, unknown in { quota_out = false, quota_unknown = true } do
	ui.command {
		id = `fixture.{name}`,
		title = `Fixture: a2, {name}`,
		run = function()
			pause = {
				harness = "codex",
				name = "Codex",
				back_at = if unknown then nil else os.time() + 2 * 3600,
				elsewhere = { { harness = "claude-code", name = "Claude Code", leftPercent = if unknown then nil else 62 } },
			}
			set_status("a2", "limited")
		end,
	}
end
stub.keep_task = function(id: string): any
	note(`keep:{id}`)
	if type(keep_answer) == "string" then
		return {
			after = function(_, _ok: any, failed: any)
				failed(keep_answer)
			end,
		}
	end
	return settle(keep_answer)
end
stub.discard_task = function(id: string): any
	note(`discard:{id}`)
	return settle(nil)
end
for name, answer in {
	conflict = { status = "conflict", into = "main", files = { "src/app.rs", "README.md", "a.txt", "b.txt" } },
	blocked = { status = "blocked", into = "main", files = { "README.md" } },
	failed = "The disk is full.",
	kept = { status = "kept", into = "main", files = {} },
} :: { [string]: any } do
	ui.command {
		id = `fixture.keep_{name}`,
		title = `Fixture: Keep answers {name}`,
		run = function()
			keep_answer = answer
		end,
	}
end
-- Nemo's conversation: nemo-1 is empty until "fixture.nemo_talks", and starting over gives nemo-2.
fixture_chats:set_key("nemo-1", { messages = {}, session = { id = "nemo-1", state = "ready", device = "mac", harness = "claude-code", model = "claude-code/sonnet", model_label = "Sonnet" } })
fixture_chats:set_key("nemo-2", { messages = {}, session = { id = "nemo-2", state = "ready", device = "mac", harness = "claude-code", model = "claude-code/opus", model_label = "Opus" } })
local nemo = require("@account/nemo") :: any
local woken = ui.state("fixture_woken", 0)
local nemo_chat, nemo_missing = "nemo-1", false
local brains: any = { next = { harness = "claude-code", model = "sonnet", reasoning = "low" } }
nemo.open = function(fresh: boolean?): any
	note(if fresh then "nemo:fresh" else "nemo:open")
	if nemo_missing then
		return {
			after = function(_, _ok: any, failed: any)
				failed("Nemo needs Claude Code or Codex: install one and sign in to it")
			end,
		}
	end
	nemo_chat = if fresh then "nemo-2" else nemo_chat
	return settle({ chatId = nemo_chat, brain = brains.next })
end
nemo.wake = function()
	woken:set(woken:peek() + 1)
end
for _, mood in { "listening", "thinking", "speaking" } do
	ui.command {
		id = `fixture.nemo_{mood}`,
		title = `Fixture: Nemo is {mood}`,
		run = function()
			nemo.call_mood:set(mood)
		end,
	}
end
ui.command {
	id = "fixture.nemo_busy",
	title = "Fixture: Nemo works on an answer, outside a call",
	run = function()
		nemo.call_mood:set(nil)
		nemo.busy:set(true)
	end,
}
local shown_n = 0
local function put(it: any)
	shown_n += 1
	it.n = shown_n
	it.title = "Write the docs"
	local list = table.clone(nemo.shown:peek())
	table.insert(list, it)
	nemo.shown:set(list)
end
for name, it in
	{
		page = { what = "page", url = "http://page-1.shown.localhost:7331/", byNemo = true },
		preview = { what = "preview", task = "a2", url = "http://web.docs.localhost:7331/", byNemo = true },
		file = { what = "file", task = "a2", path = "README.md", line = 3, byNemo = true },
		changes = { what = "changes", task = "a2", byNemo = true },
		finished = { what = "preview", task = "a2", url = "http://web.docs.localhost:7331/", byNemo = true, finished = true },
	} :: { [string]: any }
do
	ui.command {
		id = `fixture.shown_{name}`,
		title = `Fixture: Nemo shows {name}`,
		run = function()
			put(table.clone(it))
		end,
	}
end
local function nemo_asks()
	nemo.asks:set({
		{ id = "k1", what = "keep", target = "a2", title = "Write the docs" },
		{ id = "s1", what = "stop", target = "a1", title = "Fix the build" },
	})
end
ui.command { id = "fixture.nemo_asks", title = "Fixture: Nemo asks two things", run = nemo_asks }
nemo.answer = function(id: string, allow: boolean): any
	note(`nemo:{if allow then "allow" else "refuse"}:{id}`)
	local left = {}
	for _, ask in nemo.asks:peek() do
		if ask.id ~= id then
			table.insert(left, ask)
		end
	end
	nemo.asks:set(left)
	return settle({ done = allow, result = if allow then { status = "conflict", into = "main", files = { "README.md" } } else nil })
end
local remembered: any = {
	{ name = "Preferences", file = "preferences.md", lines = 3 },
	{ project = "p1", name = "shop", file = "shop.p1.md", lines = 1 },
}
nemo.memory = function(): any
	return settle(table.clone(remembered))
end
nemo.open_memory = function(project: string?): any
	note(`nemo:memory:open:{project or "preferences"}`)
	return settle(nil)
end
nemo.delete_memory = function(project: string?): any
	note(`nemo:memory:delete:{project or "preferences"}`)
	local left = {}
	for _, file in remembered do
		if file.project ~= project then
			table.insert(left, file)
		end
	end
	remembered = left
	return settle(table.clone(left))
end
nemo.brain = function(): any
	return settle(brains)
end
nemo.set_brain = function(brain: any): any
	note(`nemo:brain:{if brain then `{brain.harness}/{brain.model}` else "auto"}`)
	brains = { chosen = brain, next = brain or { harness = "claude-code", model = "sonnet" } }
	return settle(brains)
end
ui.command {
	id = "fixture.nemo_missing",
	title = "Fixture: no agent can be Nemo's brain",
	run = function()
		nemo_missing = true
	end,
}
local function nemo_talks()
	fixture_chats:set_key("nemo-1", {
		messages = {
			{ id = "n1", role = "user", text = "Fix the build of Atlas, and get the docs written. Just go." },
			{
				id = "n2",
				role = "assistant",
				text = "Two hands on deck: Claude has the build, Codex has the docs. I'll tell you when they're in.",
				blocks = {
					{ id = "d:1", kind = "delegated", what = "chats", live = false, tasks = {
						{ title = "Fix the build", chat = "a1", agent = "claude", pending = false, failed = false },
						{ title = "Write the docs", chat = "a2", agent = "openai", pending = false, failed = false },
					} },
					{ id = "t:1", kind = "text", text = "Two hands on deck: Claude has the build, Codex has the docs. I'll tell you when they're in." },
				},
			},
		},
		session = { id = "nemo-1", state = "ready", device = "mac", harness = "claude-code", model = "claude-code/sonnet", model_label = "Sonnet" },
	})
end
-- A call: the microphone hears "fixture.nemo_hears", and Nemo answers with "fixture.nemo_replies".
local dictation = require("@app/screens/chat/dictation") :: any
local ear = ui.state("fixture_ear", "ok")
local spoke = ui.state("fixture_spoke", {} :: { string })
local spoken_up = ui.state("fixture_voice", true)
local listening, following = 0, nil :: string?
local function failing(why: string): any
	return {
		after = function(_, _ok: any, bad: (any) -> ())
			ui.after(0, function()
				bad({ message = why })
			end)
		end,
	}
end
nemo.listen = function(args: any): any
	note(`nemo:microphone:{args.op}`)
	if args.op == "start" then
		if ear:peek() ~= "ok" then
			return failing(ear:peek())
		end
		listening += 1
		dictation.levels:set({ 0.2, 0.7, 0.4, 0.9, 0.3 })
		dictation.state:set({ serial = listening, phase = "listening", target = args.target })
		return settle({ serial = listening })
	elseif args.op == "stop" then
		dictation.state:set({ serial = listening, phase = "finalizing", target = "nemo" })
	elseif args.op == "cancel" then
		dictation.state:set({ phase = "idle" })
	end
	return settle(nil)
end
nemo.follow = function(chat: string?, message: string?)
	following = message
end
nemo.hear_reports = function(chat: string?)
	note(`nemo:reports:{chat or "none"}`)
end
-- Nemo tells about the tasks they started: "a1" here.
nemo.tells = function(ids: { string }): any
	return settle(if table.find(ids, "a1") then { "a1" } else {})
end
ui.command {
	id = "fixture.nemo_reports",
	title = "Fixture: Nemo says what came of a task",
	run = function()
		local all = table.clone(nemo.reports:peek())
		table.insert(all, { id = `delegated-{#all + 1}`, text = "Le port est rangé." })
		nemo.reports:set(all)
	end,
}
for id, news in
	{
		theirs = { { id = "a1", title = "Fix the build", kind = "done" } },
		mine = { { id = "b1", title = "Ship the release", kind = "done" } },
		more = { { id = "a2", title = "Write the docs", kind = "input" } },
	}
do
	ui.command {
		id = `fixture.news_{id}`,
		title = `Fixture: something happened to a task, {id}`,
		run = function()
			nemo.hear_of(news)
		end,
	}
end
nemo.speech = function(op: string, args: any?): any
	if op == "status" then
		return settle({ supported = true, installed = spoken_up:peek(), size = 167000000 })
	elseif op == "ask" then
		spoke:push(`ask {args.what} {args.title}`)
		nemo.speaking:set({ phase = "speaking" })
	elseif op == "wait" then
		spoke:push(`wait {args.heard}`)
	elseif op == "warm" then
		return settle(nil)
	elseif op == "greet" then
		spoke:push(`greet {args.language}`)
		nemo.speaking:set({ phase = "speaking" })
	elseif op == "tell" then
		local told = {}
		for _, it in args.tasks do
			table.insert(told, `{it.title}={it.kind}`)
		end
		spoke:push(`tell {table.concat(told, "+")}`)
		nemo.speaking:set({ phase = "speaking" })
	elseif op == "say" then
		spoke:push(`{args.heard}|{args.text}|{tostring(args.done)}`)
		nemo.speaking:set({ phase = "speaking" })
	else
		nemo.speaking:set({ phase = "quiet" })
	end
	return settle(nil)
end
local function nemo_hears(text: string)
	dictation.state:set({ serial = listening, phase = "final", target = "nemo", text = text })
end
local call = require("@app/screens/shell/call")
-- The line, as src/call.rs has it.
local function on_line(change: { [string]: any })
	local now: any = table.clone(nemo.line:peek())
	for k, v in change do
		now[k] = v
	end
	nemo.line:set(now)
end
nemo.call = function(op: string, args: any?): any
	note(`nemo:call:{op}{if args and args.on ~= nil then `:{tostring(args.on)}` else ""}`)
	if op == "start" then
		if ear:peek() ~= "ok" then
			return failing(ear:peek())
		end
		nemo.line:set({ phase = "listening", muted = false })
	elseif op == "mute" then
		on_line({ muted = args.on })
	else
		on_line({ phase = "off", muted = false })
		nemo.speaking:set({ phase = "quiet" })
	end
	return settle(nil)
end
local function line_hears(text: string, answer: boolean?)
	local before = nemo.line:peek().heard
	nemo.speaking:set({ phase = "quiet" })
	on_line({ phase = "listening", heard = { n = (if before then before.n else 0) + 1, text = text, answer = answer } })
end
for id, run in
	{
		voice = function() on_line({ phase = "hearing" }) end,
		words = function() line_hears("Range le port.") end,
		words_and_voice = function()
			line_hears("Range le port.")
			on_line({ phase = "hearing" })
		end,
		more = function() line_hears("Et lance les tests.") end,
		yes = function() line_hears("Oui.", true) end,
		cut = function() nemo.line:set({ phase = "off", muted = false, error = "No microphone available" }) end,
	}
do
	ui.command { id = `fixture.line_{id}`, title = `Fixture: the call, {id}`, run = run }
end
ui.command { id = "fixture.nemo_hold", title = "Fixture: hold the microphone", run = function() call.hold(nil) end }
ui.command { id = "fixture.nemo_let_go", title = "Fixture: let go of the microphone", run = call.let_go }
ui.command { id = "fixture.nemo_hears", title = "Fixture: the microphone heard a request", run = function() nemo_hears(" Range le port. ") end }
ui.command { id = "fixture.nemo_hears_nothing", title = "Fixture: the microphone heard nothing", run = function() nemo_hears(" ") end }
ui.command { id = "fixture.nemo_begins", title = "Fixture: Nemo begins an answer", run = function()
	nemo.reply:set({ message = following, text = "À vos ordres. Je", done = false })
end }
ui.command { id = "fixture.nemo_replies", title = "Fixture: Nemo's whole answer", run = function()
	nemo.reply:set({ message = following, text = "À vos ordres. Je range le port.", done = true })
end }
ui.command { id = "fixture.nemo_spoke", title = "Fixture: Nemo has finished speaking", run = function() nemo.speaking:set({ phase = "quiet" }) end }
ui.command { id = "fixture.nemo_talks", title = "Fixture: Nemo has started two tasks", run = nemo_talks }
stub.link = function(id: string): any
	note(`link:{id}`)
	return {
		after = function(_, ok: (any) -> ())
			ok(`helm-ade://open/chat/{id}?workspace=0123456789abcdef`)
		end,
	}
end
stub.collapse = function(id: string, folded: boolean)
	note(`collapse:{id}:{tostring(folded)}`)
	for _, s in model.places.sections do
		if s.id == id then
			s.collapsed = folded
		end
	end
	publish()
end
stub.rename = function(id: string, title: string)
	note(`rename:{id}:{title}`)
	find(id).title = title
	publish()
end
stub.sleep = function(id: string, until_at: number?): any
	note(`sleep:{id}:{tostring(until_at)}`)
	local c = find(id)
	if c then
		c.sleep_until = until_at
		c.woke = nil
	end
	publish()
	return { after = function(_, ok: any)
		if ok then
			ok(nil)
		end
	end }
end
stub.stop_waiting = function(id: string): any
	note(`stop_waiting:{id}`)
	local c = find(id)
	if c and c.waiting then
		local kept = {}
		for _, w in c.waiting do
			if w.kind ~= "process" then
				table.insert(kept, w)
			end
		end
		c.waiting = if #kept > 0 then kept else nil
		if not c.waiting then
			c.status = "done"
		end
	end
	publish()
	return { after = function(_, ok: any)
		if ok then
			ok(nil)
		end
	end }
end
stub.seen = function(id: string)
	note(`seen:{id}`)
	local c = find(id)
	if c and c.status == "done" then
		c.status = nil
		publish()
	end
end
stub.create = function(): any
	return ui.call("sessions.create", {})
end
stub.rename_project = function(id: string, name: string)
	note(`rename_project:{id}:{name}`)
	for _, p in model.projects do
		if p.id == id then
			p.name = name
		end
	end
	publish()
end
local icons_refused: string? = nil
ui.command {
	id = "fixture.sessions_loading",
	title = "Fixture: an engine that hasn't answered, no chats heard",
	run = function()
		unheard = true
		model.chats = {}
		model.projects = {}
		model.places.pinned = {}
		publish()
	end,
}
ui.command {
	id = "fixture.no_sessions",
	title = "Fixture: an engine that answered, with no chats",
	run = function()
		unheard = false
		model.chats = {}
		model.projects = {}
		model.places.pinned = {}
		publish()
	end,
}
ui.command { id = "fixture.icons_outdated", title = "Fixture: an engine without project icons", menu = "Fixture", run = function()
	icons_refused = "outdated"
end }
stub.set_project_access = function(id: string, access: string?): any
	note(`set_project_access:{id}:{access or "none"}`)
	for _, p in model.projects do
		if p.id == id then
			p.access = access
		end
	end
	publish()
	return {
		after = function(_, ok: (any) -> (), _fail: any)
			ui.after(0, function()
				ok(nil)
			end)
		end,
	}
end
stub.set_project_icon = function(id: string, icon: any): any
	local i = icon or {}
	if icons_refused then
		local word = icons_refused
		note(`set_project_icon_refused:{id}`)
		return {
			after = function(_, _ok: any, fail: ((any) -> ())?)
				ui.after(0, function()
					if fail then
						fail({ message = word })
					end
				end)
			end,
		}
	end
	note(`set_project_icon:{id}:{i.emoji or ""}:{i.image or ""}:{i.hue or ""}`)
	for _, p in model.projects do
		if p.id == id then
			p.icon = if i.emoji or i.image or i.hue then { emoji = i.emoji, image = i.image, hue = i.hue } else nil
		end
	end
	publish()
	return {
		after = function(_, ok: (any) -> (), _fail: any)
			ui.after(0, function()
				ok(nil)
			end)
		end,
	}
end

local projects_stub = require("@account/projects") :: any
local answer_ms = 0
ui.command {
	id = "fixture.slow_folders",
	title = "Fixture: an engine slow to list folders",
	run = function()
		answer_ms = 600
	end,
}
local function answer(value: any): any
	return {
		after = function(_, ok: (any) -> (), fail: ((any) -> ())?)
			ui.after(answer_ms, function()
				if type(value) == "table" and value.refused then
					if fail then
						fail(value.refused)
					end
				else
					ok(value)
				end
			end)
		end,
	}
end
local HOMES = { mac = "/Users/me", box = "/home/me" }
projects_stub.folders = function(device: string, path: string?): any
	note(`folders:{device}:{path or "~"}`)
	local at = path or HOMES[device]
	if path == "/gone" then
		return answer({ refused = "No such file or directory (os error 2)" })
	end
	if at == HOMES[device] then
		return answer({
			path = at,
			truncated = false,
			entries = {
				{ name = "code", is_dir = true, is_repo = false },
				{ name = "notes", is_dir = true, is_repo = true },
				{ name = ".cache", is_dir = true, is_repo = false },
				{ name = "todo.txt", is_dir = false, is_repo = false },
			},
		})
	end
	if at == "/var" then
		return answer({
			path = at,
			truncated = false,
			entries = { { name = "folders", is_dir = true, is_repo = false }, { name = "run", is_dir = false, is_repo = false } },
		})
	end
	if at == "/work" then
		return answer({ path = at, truncated = false, entries = { { name = "atlas", is_dir = true, is_repo = true } } })
	end
	return answer({ path = at, truncated = false, entries = { { name = "zephyr", is_dir = true, is_repo = true } } })
end
projects_stub.drives = function(device: string): any
	note(`drives:{device}`)
	return answer({ { name = "Work", path = "/work" } })
end
local searched: { [string]: number } = {}
projects_stub.search_home = function(device: string, query: string): any
	note(`search_home:{device}:{query}`)
	searched[query] = (searched[query] or 0) + 1
	if query == "" or searched[query] == 1 then
		return answer({ matches = {}, indexing = query ~= "" })
	end
	local home = HOMES[device]
	return answer({
		matches = {
			{ path = `{home}/code/zephyr`, relative = "code/zephyr", is_repo = true },
			{ path = `{home}/code`, relative = "code", is_repo = false },
		},
		indexing = false,
	})
end
projects_stub.release_home = function(device: string)
	note(`release_home:{device}`)
end
projects_stub.clone = function(device: string, url: string, parent: string): any
	note(`clone:{device}:{url}:{parent}`)
	local name = string.match(url, "([^/]+)%.git$") or string.match(url, "([^/]+)$") or "repo"
	return answer({ path = `{parent}/{name}`, name = name })
end
local made = 0
projects_stub.create = function(device: string, path: string, git: boolean, repo: string?): any
	note(`create:{device}:{path}:{tostring(git)}{if repo then `:{repo}` else ""}`)
	made += 1
	local id = `new{made}`
	ui.after(0, function()
		local name = string.match(path, "([^/\\]+)$") or path
		table.insert(model.projects, { id = id, name = name, device = device, path = path, git = git, github = repo })
		publish()
	end)
	return answer(id)
end
local uploaded: { [string]: string } = {}
projects_stub.artwork = function(_p: any, done: (string?) -> ())
	ui.after(0, function()
		done(nil)
	end)
end
projects_stub.picture_size = function(path: string): any
	note(`picture_size:{path}`)
	if string.find(path, "plate-3-sunrise", 1, true) then
		return answer({ w = 2100, h = 700 })
	end
	return answer({ w = 64, h = 64 })
end
projects_stub.upload_icon = function(path: string, crop: any): any
	note(`upload_icon:{path}:{math.floor(crop.side + 0.5)}`)
	if string.find(path, "offline", 1, true) then
		return answer({ refused = { message = "offline" } })
	end
	if string.find(path, "unavailable", 1, true) then
		return answer({ refused = { message = "unavailable" } })
	end
	local url = `https://edge.test/auth/avatars/{string.rep("a", 32)}`
	uploaded[url] = path
	return answer(url)
end
projects_stub.forget_icon = function(url: string)
	note(`forget_icon:{url}`)
end
projects_stub.icon_file = function(url: string): any
	return answer(uploaded[url] or "assets/favicons/zeron.png")
end
projects_stub.delete = function(id: string): any
	note(`delete_project:{id}`)
	for i, p in model.projects do
		if p.id == id then
			table.remove(model.projects, i)
			break
		end
	end
	for i = #model.chats, 1, -1 do
		if model.chats[i].project == id then
			table.remove(model.chats, i)
		end
	end
	publish()
	return answer(nil)
end
stub.rename_project_or_say = function(id: string, name: string): any
	stub.rename_project(id, name)
	return answer(nil)
end
files_api.reveal = function(target: any, path: string): any
	note(`reveal:{target.space or target.chat or ""}:{target.root or ""}:{path}`)
	return settle(nil)
end
stub.stop = function(id: string): any
	note(`stop:{id}`)
	local c = find(id)
	if c then
		c.status = nil
	end
	publish()
	return answer(nil)
end
ui.command {
	id = "fixture.engine_offline",
	title = "Fixture: no engine to ask",
	run = function()
		no_engine = true
		model.devices = {}
		model.projects = {}
		model.chats = {}
		publish()
	end,
}
ui.command {
	id = "fixture.running_projects",
	title = "Fixture: Atlas busy twice, and Solo's one session running",
	run = function()
		local c = find("a2")
		if c then
			c.status = "working"
		end
		table.insert(model.projects, { id = "solo", name = "Solo", device = "mac", path = "/work/solo", git = true })
		table.insert(model.chats, { id = "s1", title = "Only one", project = "solo", device = "mac", status = "working", updated = NOW - 60, created = NOW - HOUR, agent = "claude" })
		publish()
	end,
}
ui.command {
	id = "fixture.nothing_heard",
	title = "Fixture: an engine that hasn't answered, nothing heard at all",
	run = function()
		unheard = true
		model.devices = {}
		model.projects = {}
		model.chats = {}
		publish()
	end,
}
ui.command {
	id = "fixture.more_devices",
	title = "Fixture: an old laptop and a desktop too",
	run = function()
		for _, d in model.devices do
			if d.id == "mac" then
				d.version = "0.2.140"
			elseif d.id == "box" then
				d.version = "0.2.139"
				d.seen = NOW - 3 * HOUR
			end
		end
		table.insert(model.devices, { id = "studio", name = "Mac Studio", platform = "macos", here = false, online = true, version = "0.2.140" })
		table.insert(model.devices, { id = "air", name = "Old MacBook Air", platform = "macos", here = false, seen = NOW - 41 * DAY, version = "0.2.88" })
		table.insert(model.projects, { id = "cartography", name = "Cartography", device = "studio", path = "/Users/ada/src/cartography", git = true })
		table.insert(model.projects, { id = "notes", name = "notes", device = "mac", path = "/Users/ada/Documents/notes", git = false })
		table.insert(model.projects, { id = "thesis", name = "Thesis", device = "air", path = "/Users/ada/thesis", git = true })
		publish()
	end,
}

local opened_tabs = ui.state("fixture_opened_tabs", 0)
local function panel_screen(): any
	return require("@app/screens/panel")
end
local function here(): string?
	local s = require("@app/screens/shell/route").session:peek()
	return if s then s.id else nil
end
for _, source in { "pr", "file", "url", "terminal" } do
	ui.command {
		id = `fixture.open_{source}`,
		title = `Fixture: open a {source} in the panel`,
		run = function()
			opened_tabs:add(1)
			local n, p = opened_tabs:peek(), panel_screen()
			if source == "pr" then
				p.open_plugin_tab(here(), { plugin = "github", kind = "pr", title = `PR #{n}`, data = { key = `pr{n}` } })
			elseif source == "file" then
				p.open_file(here(), `src/file{n}.rs`)
			elseif source == "url" then
				p.open_url(here(), `https://example.com/{n}`)
			else
				local state = require("@app/screens/panel/state")
				local k = state.key(here(), nil)
				if k then
					state.open(k, "terminal")
				end
			end
		end,
	}
end

ui.command {
	id = "wait_on_tests",
	title = "Write the docs waits on its tests",
	run = function()
		local c = find("a2")
		c.status = "waiting"
		c.waiting = { { id = "bn1", kind = "process", label = "cargo test" } }
		publish()
	end,
}
ui.command {
	id = "activity_view",
	title = "The sidebar shows Activity",
	run = function()
		local act = require("@app/screens/shell/activity")
		act.on:set(true)
	end,
}
ui.command {
	id = "delegate",
	title = "Write the docs waits on its subagents",
	run = function()
		local c = find("a2")
		c.status = "waiting"
		c.waiting_since = os.time() - 4 * 60 - 5
		c.waiting = {
			{ id = "t1", kind = "chat", label = "Check the code samples", chat = "k1", device = model.devices[#model.devices].id, harness_name = "Codex" },
			{ id = "t2", kind = "chat", label = "Read the old guide", chat = "k2", device = c.device, harness_name = "Cursor" },
		}
		publish()
	end,
}
ui.command {
	id = "delegate_asks",
	title = "A subagent of Write the docs asks for approval",
	run = function()
		local now = table.clone(sessions.now:peek() :: any)
		now.children = { a2 = {
			{ id = "k1", parent = "a2", title = "Check the code samples", device = model.devices[#model.devices].id, status = "input", updated = 20, created = 20, child_kind = "subagent", harness_name = "Codex" },
		} }
		sessions.now:set(now)
		ui.shared("chat.asks", {} :: { [string]: string }):set({ k1 = "approval" })
	end,
}
ui.command {
	id = "sleep_a3",
	title = "Tidy the tests sleeps",
	run = function()
		stub.sleep("a3", os.time() + 2 * 3600 + 60)
	end,
}
ui.command {
	id = "woke",
	title = "Tidy the tests woke from sleep",
	run = function()
		local c = find("a3")
		c.sleep_until = nil
		c.woke = os.time() - 30
		c.updated = os.time() - 30
		publish()
	end,
}
ui.command {
	id = "work",
	title = "Write the docs starts working",
	run = function()
		find("a2").status = "working"
		find("a2").updated = os.time()
		publish()
	end,
}
ui.command {
	id = "finish",
	title = "Fix the build finishes",
	run = function()
		find("a1").status = "done"
		publish()
	end,
}
ui.command {
	id = "rename_elsewhere",
	title = "Tidy the tests renamed on another device",
	run = function()
		find("a3").title = "Tidy every test"
		publish()
	end,
}
local function day_start(at: number): number
	local d = os.date("*t", at) :: any
	d.hour, d.min, d.sec = 0, 0, 0
	return os.time(d)
end
ui.command {
	id = "archived_days",
	title = "Archived: 37 sessions over the days",
	run = function()
		local titles = { "Port the sidebar fold", "Fix flaky login test", "Draft release notes", "Investigate memory spike", "Refactor engine RPC", "Theme picker polish", "Warm up the build box", "Update onboarding copy", "Bisect the scroll bug", "Rename settings keys", "Wire the panel home", "Audit the icon set" }
		local now = os.time()
		local today = day_start(now)
		local function at(i: number): number
			if i <= 3 then
				return math.max(today, now - i)
			elseif i <= 6 then
				return day_start(today - 43200) + 43200 + i
			elseif i <= 10 then
				return day_start(today - 3 * 86400) + 43200 + i
			end
			return day_start(today - (10 + i) * 86400) + 43200
		end
		model.archived = {}
		for i = 1, 37 do
			local p = if i % 3 == 0 then "borealis" else "atlas"
			table.insert(model.archived, {
				id = `ar{i}`,
				title = if i <= #titles then titles[i] else `{titles[(i - 1) % #titles + 1]} {i}`,
				project = p,
				device = if p == "borealis" then "box" else "mac",
				updated = at(i),
				created = at(i) - 3 * HOUR,
				agent = if i % 4 == 1 then "openai" else "claude",
				harness = if i % 4 == 1 then "codex" else nil,
			})
		end
		publish()
	end,
}
ui.command {
	id = "archived_none",
	title = "Archived: none",
	run = function()
		model.archived = {}
		publish()
	end,
}
ui.command {
	id = "archived_restored_elsewhere",
	title = "Archived: the first restored on another device",
	run = function()
		local c = table.remove(model.archived, 1)
		if c then
			table.insert(model.chats, c)
		end
		publish()
	end,
}
ui.command {
	id = "archived_delete_fails",
	title = "Archived: the host refuses to delete two",
	run = function()
		refused.ar2 = true
		refused.ar3 = true
	end,
}
ui.command {
	id = "session_delete_fails",
	title = "The host refuses to delete “Tidy the tests”",
	run = function()
		refused.a3 = true
	end,
}
ui.command {
	id = "archive_many",
	title = "Thirty sessions archived elsewhere",
	run = function()
		for i = 1, 30 do
			table.insert(model.archived, { id = `old{i}`, title = `Old {i}`, project = "atlas", device = "mac", updated = NOW - (100 + i) * HOUR, created = NOW - (200 + i) * HOUR, agent = "claude" })
		end
		publish()
	end,
}
local thousands = ui.state("fixture_archive_thousands", false)
local function archive_thousands()
	for i = 1, 2000 do
		local plain = i % 7 == 0
		table.insert(model.archived, {
			id = `many{i}`,
			title = `Chat {i}`,
			project = if plain then nil else "atlas",
			device = if plain then "gone" else "mac",
			updated = NOW - (200 + i) * HOUR,
			created = NOW - (300 + i) * HOUR,
			agent = "claude",
		})
	end
	publish()
end
if thousands:peek() then
	archive_thousands()
end
ui.command {
	id = "archive_thousands",
	title = "Two thousand sessions archived",
	run = function()
		thousands:set(true)
		archive_thousands()
	end,
}
for _, n in { 0, 3, 120 } do
	ui.command {
		id = `subagents_{n}`,
		title = `Fix the build runs {n} subagents`,
		run = function()
			for _, c in model.chats do
				if c.id == "a1" then
					(c :: any).running_subagents = n
				end
			end
			publish()
		end,
	}
end
ui.command {
	id = "none_left",
	title = "Every session archived elsewhere",
	run = function()
		for _, c in model.chats do
			table.insert(model.archived, 1, c)
		end
		model.chats = {}
		publish()
	end,
}
ui.command {
	id = "no_projects",
	title = "No projects yet (a first launch)",
	run = function()
		model.projects = {}
		model.chats = {}
		model.archived = {}
		publish()
	end,
}
ui.command {
	id = "registry_session",
	title = "A session on Factory Droid",
	run = function()
		table.insert(model.chats, { id = "reg1", title = "Moved to Factory Droid", project = "atlas", device = "mac", updated = NOW - 3 * HOUR, created = NOW - 6 * HOUR, agent = "acp.factory-droid", harness = "acp.factory-droid" })
		publish()
	end,
}
local messages = 0
ui.command {
	id = "message",
	title = "A message lands in a running chat",
	run = function()
		local live = {}
		for _, c in model.chats do
			table.insert(live, c)
		end
		table.sort(live, function(a: any, b: any): boolean
			return a.updated > b.updated
		end)
		local c = live[math.min(3, #live)]
		if c then
			messages += 1
			c.updated = NOW + messages
			publish()
		end
	end,
}
ui.command {
	id = "arrive",
	title = "A new session arrives",
	run = function()
		table.insert(model.chats, 1, { id = "a4", title = "Brand new", project = "atlas", device = "mac", updated = os.time(), created = os.time(), agent = "claude" })
		publish()
	end,
}
ui.command {
	id = "many",
	title = "Four hundred sessions",
	run = function()
		for i = 1, 400 do
			table.insert(model.chats, { id = `m{i}`, title = `Many {i}`, project = "borealis", device = "box", updated = NOW - 100 * HOUR - i, created = NOW - 100 * HOUR - i, agent = "claude" })
		end
		publish()
	end,
}
ui.command {
	id = "scale",
	title = "Five hundred repositories, fifteen hundred sessions",
	run = function()
		model.chats = {}
		for i = 1, 500 do
			table.insert(model.projects, { id = `r{i}`, name = `Repo {i}`, device = "mac", path = `/work/r{i}`, git = true })
			for k = 1, 3 do
				local n = (i - 1) * 3 + k
				local age = if n <= 50 then n * 60 elseif n <= 500 then DAY + n * 600 else 30 * DAY + n * 60
				table.insert(model.chats, { id = `s{n}`, title = `Session {n}`, project = `r{i}`, device = "mac", branch = `r{i}-{k}`, updated = os.time() - age, created = os.time() - age - HOUR, agent = "claude" })
			end
		end
		publish()
	end,
}
ui.command {
	id = "scale_work",
	title = "An old session starts working",
	run = function()
		local s = find("s900")
		s.status = "working"
		s.updated = os.time()
		publish()
	end,
}
ui.command {
	id = "plugin_page",
	title = "A plugin's page",
	run = function()
		require("@app/screens/shell/route").plugin_page("fixture", "board")
	end,
}
ui.command {
	id = "many_projects",
	title = "Six more projects on this computer",
	run = function()
		for i = 1, 6 do
			table.insert(model.projects, { id = `p{i}`, name = `Proj {i}`, device = "mac", path = `/work/p{i}`, git = true })
			table.insert(model.chats, { id = `q{i}`, title = `Work in Proj {i}`, project = `p{i}`, device = "mac", updated = NOW - (10 + i) * HOUR, created = NOW - (20 + i) * HOUR, agent = "claude" })
		end
		publish()
	end,
}
ui.command {
	id = "empty_projects",
	title = "Two projects with only archived sessions, one just added",
	run = function()
		table.insert(model.projects, { id = "cobalt", name = "Cobalt", device = "mac", path = "/work/cobalt", git = true })
		table.insert(model.projects, { id = "dune", name = "Dune", device = "box", path = "/srv/dune", git = true })
		table.insert(model.projects, { id = "ember", name = "Ember", device = "mac", path = "/work/ember", git = true })
		table.insert(model.archived, { id = "c1", title = "Old Cobalt work", project = "cobalt", device = "mac", updated = NOW - 72 * HOUR, created = NOW - 80 * HOUR, agent = "claude" })
		table.insert(model.archived, { id = "d1", title = "Old Dune work", project = "dune", device = "box", updated = NOW - 96 * HOUR, created = NOW - 100 * HOUR, agent = "claude" })
		publish()
	end,
}
ui.command {
	id = "many_empty_projects",
	title = "Sixty projects with only archived sessions",
	run = function()
		for i = 1, 60 do
			table.insert(model.projects, { id = `g{i}`, name = `Gone {i}`, device = "mac", path = `/work/g{i}`, git = true })
			table.insert(model.archived, { id = `ga{i}`, title = `Gone work {i}`, project = `g{i}`, device = "mac", updated = NOW - (200 + i) * HOUR, created = NOW - (210 + i) * HOUR, agent = "claude" })
		end
		publish()
	end,
}
for id, url in {
	click_pr_link = "https://github.com/acme/atlas/pull/12/files",
	click_issue_link = "https://github.com/acme/atlas/issues/12",
	click_other_link = "https://example.com/acme/atlas/pull/12",
} do
	ui.command {
		id = id,
		title = id,
		run = function()
			require("@ds/links").take(url)
		end,
	}
end
ui.command {
	id = "atlas_cloned_on_box",
	title = "Atlas is cloned on devbox",
	run = function()
		for _, p in model.projects do
			if p.id == "atlas" then
				p.repository, p.created = "commit:atlas", 100
			end
		end
		table.insert(model.projects, { id = "atlas-clone", name = "atlas-clone", device = "box", path = "/srv/atlas-clone", git = true, repository = "commit:atlas", created = 200 })
		table.insert(model.chats, { id = "cl1", title = "On the clone", project = "atlas-clone", device = "box", updated = NOW - 30 * HOUR, created = NOW - 30 * HOUR })
		publish()
	end,
}
ui.command {
	id = "partner_chats",
	title = "Five more chats",
	run = function()
		for i = 1, 5 do
			table.insert(model.chats, { id = `p{i}`, title = `Partner {i}`, project = "atlas", device = "mac", updated = NOW - 40 * HOUR - i, created = NOW - 40 * HOUR - i })
		end
		publish()
	end,
}
ui.command {
	id = "long_titles",
	title = "Two chats with long titles",
	run = function()
		find("a1").title = "Desktop app performance investigation, first pass"
		find("a2").title = "Desktop app performance investigation, second pass"
		publish()
	end,
}
ui.command {
	id = "cobalt_arrives",
	title = "A session starts in Cobalt",
	run = function()
		table.insert(model.chats, 1, { id = "c2", title = "Back in Cobalt", project = "cobalt", device = "mac", status = "working", updated = os.time(), created = os.time(), agent = "claude" })
		publish()
	end,
}
ui.command {
	id = "proj6_asks",
	title = "Work in Proj 6 waits on you",
	run = function()
		find("q6").status = "input"
		publish()
	end,
}
ui.command {
	id = "atlas_on_box",
	title = "Atlas has a session on devbox",
	run = function()
		table.insert(model.chats, { id = "a5", title = "Profile on the box", project = "atlas", device = "box", updated = NOW - 30 * 60, created = NOW - 40 * 60, agent = "claude" })
		publish()
	end,
}
ui.command {
	id = "atlas_twin_on_box",
	title = "Atlas has a folder on devbox too",
	run = function()
		table.insert(model.projects, { id = "atlas-box", name = "Atlas", device = "box", path = "/srv/atlas", git = true })
		publish()
	end,
}
ui.command {
	id = "side_chats",
	title = "Fix the build has two side chats",
	run = function()
		(model :: any).children = {
			a1 = {
				{ id = "s1", parent = "a1", title = "Look into the flake", device = "mac", updated = NOW - 30, created = NOW - 5 * HOUR, agent = "claude" },
				{ id = "s2", parent = "a1", title = "Write the changelog", device = "mac", updated = NOW - 2 * HOUR, created = NOW - HOUR, agent = "openai" },
			},
		}
		publish()
	end,
}
ui.command {
	id = "tidy_side_chats",
	title = "Tidy the tests has three side chats",
	run = function()
		(model :: any).deleted_with = { a3 = { subagents = 0, sides = 3 } };
		(model :: any).children = {
			a3 = {
				{ id = "t1", parent = "a3", title = "Split the slow suite", device = "mac", updated = NOW - 40, created = NOW - HOUR, agent = "claude" },
				{ id = "t2", parent = "a3", title = "Drop the dead fixtures", device = "mac", updated = NOW - 50, created = NOW - HOUR, agent = "claude", child_kind = "side" },
				{ id = "t3", parent = "a3", title = "Run it on the box", device = "box", updated = NOW - 60, created = NOW - HOUR, agent = "claude", child_kind = "subagent" },
			},
			t1 = {
				{ id = "t4", parent = "t1", title = "Time each test", device = "mac", updated = NOW - 70, created = NOW - HOUR, agent = "claude" },
			},
		}
		publish()
	end,
}
ui.command {
	id = "tidy_subagent",
	title = "Tidy the tests has a subagent",
	run = function()
		local kids = (model :: any).children or {}
		kids.a3 = kids.a3 or {}
		table.insert(kids.a3, { id = "t5", parent = "a3", title = "Find the flaky one", device = "mac", updated = NOW - 80, created = NOW - HOUR, agent = "claude", child_kind = "subagent" })
		;(model :: any).children = kids
		local with = (model :: any).deleted_with or {}
		with.a3 = { subagents = 1, sides = if with.a3 then with.a3.sides else 0 };
		(model :: any).deleted_with = with
		publish()
	end,
}
ui.command {
	id = "crowd_atlas",
	title = "Six more sessions in Atlas",
	run = function()
		for i = 1, 6 do
			table.insert(model.chats, { id = `x{i}`, title = `Atlas {i}`, project = "atlas", device = "mac", updated = NOW - (3 + i) * HOUR, created = NOW - (10 + i) * HOUR, agent = "claude" })
		end
		publish()
	end,
}
ui.command {
	id = "atlas_asks",
	title = "Atlas 6 waits on you",
	run = function()
		find("x6").status = "input"
		publish()
	end,
}
ui.command {
	id = "atlas_answered",
	title = "Atlas 6 answered",
	run = function()
		find("x6").status = nil
		publish()
	end,
}
ui.command {
	id = "tall_atlas",
	title = "Fifty more sessions in Atlas, one near its foot working",
	run = function()
		for i = 1, 50 do
			table.insert(model.chats, { id = `y{i}`, title = `Atlas {i}`, project = "atlas", device = "mac", status = if i == 45 then "working" else nil, updated = NOW - (3 + i) * HOUR, created = NOW - (60 + i) * HOUR, agent = "claude" })
		end
		publish()
	end,
}
ui.command {
	id = "borealis_moves",
	title = "Answer the review moves",
	run = function()
		find("b2").updated = os.time() + 5
		publish()
	end,
}
local asks = ui.shared("chat.asks", {} :: { [string]: string })
ui.command {
	id = "ask",
	title = "Write the docs asks for approval",
	run = function()
		find("a2").status = "input"
		publish()
		asks:set({ a2 = "approval" })
	end,
}
local sidebar_filter = ui.shared("sidebar.filter", nil :: any)
local sidebar_filter_by = ui.shared("sidebar.filter_by", nil :: any)
ui.command {
	id = "focus",
	title = "Focus shows working sessions only",
	run = function()
		sidebar_filter_by:set("Focus")
		sidebar_filter:set({ statuses = { "working", "nonsense" }, by = "Focus" })
	end,
}
ui.command {
	id = "focus_garbled",
	title = "A filter of the wrong shape",
	run = function()
		sidebar_filter:set({ statuses = "working", by = 7 })
	end,
}
ui.command {
	id = "reconnect",
	title = "The sessions go loading, then arrive",
	run = function()
		sessions.now:set({ state = "loading", devices = {}, projects = {}, chats = {}, archived = {}, places = { pinned = {}, sections = {} }, places_ready = false } :: any)
		ui.after(0, publish)
	end,
}
ui.command {
	id = "pin",
	title = "Write the docs pinned",
	run = function()
		model.places = { pinned = { "a2" }, sections = model.places.sections }
		publish()
	end,
}
ui.command {
	id = "section",
	title = "A section of yours",
	run = function()
		model.places = { pinned = {}, sections = { { id = "later", name = "Later", sessions = { "b2" } } } }
		publish()
	end,
}
ui.command {
	id = "long_section",
	title = "A section with a long name",
	run = function()
		model.places = { pinned = {}, sections = { { id = "later", name = "Everything to read again before the release goes out on Friday", sessions = { "b2" } } } }
		publish()
	end,
}
ui.command {
	id = "fold_elsewhere",
	title = "Later folded on another device",
	run = function()
		local later = model.places.sections[1]
		if later then
			later.collapsed = true
			publish()
		end
	end,
}
ui.command {
	id = "hold_echo",
	title = "The engine answers places only when told",
	run = function()
		holding = true
	end,
}
ui.command {
	id = "tick",
	title = "A session's state moves (the places as the engine has them)",
	run = function()
		local c = model.chats[1]
		c.updated += 1
		publish()
	end,
}
ui.command {
	id = "echo",
	title = "The engine answers the places held",
	run = function()
		if held then
			for _, s in held.sections do
				for _, o in model.places.sections do
					if o.id == s.id then
						s.collapsed = o.collapsed
					end
				end
			end
			model.places = held
			held = nil
			publish()
		end
	end,
}
ui.command {
	id = "project_arrives",
	title = "A project arrives",
	run = function()
		table.insert(model.projects, { id = "cosmos", name = "Cosmos", device = "mac", path = "/work/cosmos", git = false })
		table.insert(model.chats, { id = "c1", title = "First in Cosmos", project = "cosmos", device = "mac", updated = os.time(), created = os.time(), agent = "claude" })
		publish()
	end,
}

local typed = ui.state("fixture_settings_query", "")
ui.command {
	id = "settings_typed",
	title = "Something typed in the settings search",
	run = function()
		typed:set("theme")
	end,
}
ui.command {
	id = "grouped_pages",
	title = "Settings pages under headings, a search over them",
	run = function()
		local settings = require("@app/screens/shell/settings")
		settings.head(function(): Node
			return ui.text { id = "settings-search", "Search settings" }
		end, { replaces = function(): boolean
			return typed:get() ~= ""
		end })
		settings.add { id = "profile", title = "Profile", group = "Personal", before = "general", view = function(): Node
			return ui.text { "Your profile" }
		end }
		settings.add { id = "devices", title = "Fixture page", group = "Devices", before = "archived", view = function(): Node
			return ui.text { "Fixture page" }
		end }
	end,
}

local function editor(): any
	return require("@app/screens/shell/project_editor")
end
ui.command { id = "fixture.edit_project", title = "Fixture: edit project", menu = "Fixture", run = function()
	editor().open("borealis")
end }
ui.command { id = "fixture.edit_project_atlas", title = "Fixture: edit Atlas", menu = "Fixture", run = function()
	editor().open("atlas")
end }
ui.command { id = "fixture.edit_project_atlas_clone", title = "Fixture: edit Atlas's clone", menu = "Fixture", run = function()
	editor().open("atlas-clone")
end }
ui.command { id = "fixture.edit_project_emoji", title = "Fixture: edit project, emoji", menu = "Fixture", run = function()
	editor().open("borealis", { kind = "emoji", emoji = "🚀", hue = "amber" })
end }
ui.command { id = "fixture.edit_project_image", title = "Fixture: edit project, image", menu = "Fixture", run = function()
	editor().open("borealis", {
		kind = "image",
		picture = { path = "assets/art/plate-3-sunrise.jpg", w = 2100, h = 700 },
		zoom = 1.35,
		centre = { x = 0.62, y = 0.5 },
	})
end }
ui.command { id = "fixture.edit_project_drop", title = "Fixture: edit project, image to drop", menu = "Fixture", run = function()
	editor().open("borealis", { kind = "image" })
end }
ui.command { id = "fixture.project_icons", title = "Fixture: projects with icons", menu = "Fixture", run = function()
	for _, p in model.projects do
		if p.id == "atlas" then
			p.icon = { emoji = "🚀", hue = "amber" }
		elseif p.id == "borealis" then
			p.icon = { image = "https://edge.test/auth/avatars/" .. string.rep("b", 32) }
		end
	end
	publish()
end }

publish()

local plugins_on = ui.state("shell_fixture.plugins", false)
ui.effect(function()
	if plugins_on:get() then
		require("@app/screens/plugins")
	end
end)
ui.command { id = "theme_light", title = "Light theme", run = function() ui.theme.follow_system(false); ui.theme.current:set("zeron-light") end }
ui.command { id = "theme_dark", title = "Dark theme", run = function() ui.theme.follow_system(false); ui.theme.current:set("zeron-dark") end }
local shell = require("@app/screens/shell")
return shell()
