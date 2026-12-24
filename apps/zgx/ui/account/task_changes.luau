-- How many lines each task changed in its own copy of the project, for the left column. Counted one task at a time, and again only once the task has moved on.

local sessions = require("@account/sessions")

local M = {}

export type Changes = { added: number, removed: number }
M.by = ui.state("task_changes", {} :: { [string]: Changes })

local MOST = 30
local counted: { [string]: string } = {}
local queue: { string } = {}
local counting = false

-- `work`: what the engine said of it (zeron_engine::task_work::TaskWork).
function M.took(id: string, work: any)
	local some = type(work) == "table" and work.isolated == true and (work.additions or 0) + (work.deletions or 0) > 0
	M.by:set_key(id, if some then { added = work.additions, removed = work.deletions } else nil)
end

function M.forget(id: string)
	M.by:set_key(id, nil)
end

local function next_one()
	local id = table.remove(queue, 1)
	if not id then
		counting = false
		return
	end
	counting = true
	sessions.task_work(id):after(function(work: any)
		M.took(id, work)
		next_one()
	end, next_one)
end

-- Only a task that works elsewhere than in its project's own folder has lines of its own.
local function apart(chat: sessions.Chat, paths: { [string]: string }): boolean
	local own = if chat.project then paths[chat.project] else nil
	return own ~= nil and chat.cwd ~= nil and chat.cwd ~= own
end

function M.watch()
	ui.effect(function()
		local now = sessions.now:get()
		local paths: { [string]: string } = {}
		for _, p in now.projects do
			paths[p.id] = p.path
		end
		local due: { sessions.Chat } = {}
		for _, c in now.chats do
			local working = c.status == "working" or c.status == "connecting" or c.status == "waiting"
			if not working and apart(c, paths) and counted[c.id] ~= `{c.status}@{c.turn}` then
				table.insert(due, c)
			end
		end
		table.sort(due, function(a, b)
			return a.updated > b.updated
		end)
		for i, c in due do
			if i > MOST then
				break
			end
			counted[c.id] = `{c.status}@{c.turn}`
			if not table.find(queue, c.id) then
				table.insert(queue, c.id)
			end
		end
		if not counting then
			next_one()
		end
	end)
end

return M
