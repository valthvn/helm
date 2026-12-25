-- Bots and their Routines, as the engine sends them (src/bots.rs): one lasting helper per Bot,
-- one conversation, its memory and the times it runs by itself.

local M = {}

export type When =
	{ kind: "every", minutes: number }
	| { kind: "weekly", weekdays: { string }, hour: number, minute: number? }

export type Bot = {
	id: string,
	name: string,
	face: string,
	mission: string,
	project_id: string?,
	harness: string,
	model: string?,
	reasoning: string?,
	chat_id: string,
	paused: boolean,
	created_at: number?,
	state: ("working" | "waiting")?,
	unread: number?,
	next_at: number?,
	preview: string?,
	preview_kind: ("nothing_new" | "waiting" | "routine")?,
}

export type Routine = {
	id: string,
	bot_id: string,
	instruction: string,
	when: When,
	enabled: boolean,
	next_at: number?,
	last_run: { at: number?, outcome: string }?,
}

export type Now = { state: string, bots: { Bot }, routines: { Routine } }

M.now = ui.shared("bots", { state = "loading", bots = {}, routines = {} } :: Now)

local function by(list: { any }, field: string, value: string): any?
	for _, item in list do
		if item[field] == value then
			return item
		end
	end
	return nil
end

function M.by_id(id: string?): Bot?
	if not id then
		return nil
	end
	return by(M.now:get().bots, "id", id)
end

function M.by_chat(chat_id: string?): Bot?
	if not chat_id then
		return nil
	end
	return by(M.now:get().bots, "chat_id", chat_id)
end

function M.routines_of(bot_id: string): { Routine }
	local out: { Routine } = {}
	for _, routine in M.now:get().routines do
		if routine.bot_id == bot_id then
			table.insert(out, routine)
		end
	end
	return out
end

function M.next_at(bot: Bot): number?
	local at = bot.next_at
	for _, routine in M.now:get().routines do
		if routine.bot_id == bot.id and routine.enabled and routine.next_at then
			at = if at then math.min(at, routine.next_at) else routine.next_at
		end
	end
	return at
end

local function bot_req(req: { [string]: any }): { [string]: any }
	return {
		name = req.name,
		face = req.face,
		mission = req.mission,
		project_id = req.project_id,
		harness = req.harness,
		model = req.model,
		reasoning = req.reasoning,
	}
end

function M.create(req: { [string]: any }): any
	return ui.call("bots.create", bot_req(req))
end

function M.change(bot_id: string, req: { [string]: any }): any
	local asked = bot_req(req)
	asked.bot_id = bot_id
	return ui.call("bots.change", asked)
end

function M.set_paused(bot_id: string, paused: boolean): any
	return ui.call("bots.set_paused", { bot_id = bot_id, paused = paused })
end

function M.delete(bot_id: string): any
	return ui.call("bots.delete", { bot_id = bot_id })
end

function M.add_routine(bot_id: string, instruction: string, when: When, enabled: boolean): any
	return ui.call("bots.add_routine", { bot_id = bot_id, instruction = instruction, when = when, enabled = enabled })
end

function M.change_routine(routine_id: string, instruction: string, when: When): any
	return ui.call("bots.change_routine", { routine_id = routine_id, instruction = instruction, when = when })
end

function M.set_routine_enabled(routine_id: string, enabled: boolean): any
	return ui.call("bots.set_routine_enabled", { routine_id = routine_id, enabled = enabled })
end

function M.delete_routine(routine_id: string): any
	return ui.call("bots.delete_routine", { routine_id = routine_id })
end

function M.run_now(routine_id: string): any
	return ui.call("bots.run_now", { routine_id = routine_id })
end

-- Reads the Bot's memory, or removes one line and returns what is left.
function M.memory(bot_id: string, forget: string?): any
	return ui.call("bots.memory", { bot_id = bot_id, forget = forget })
end

-- The first thing the person asked in a task, for a Bot made from it.
function M.task_request(chat_id: string): any
	return ui.call("bots.task_request", chat_id)
end

return M
