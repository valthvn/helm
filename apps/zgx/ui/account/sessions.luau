local M = {}

export type Chat = {
	id: string,
	title: string,
	project: string?,
	device: string,
	branch: string?,
	cwd: string?,
	status: string?,
	updated: number,
	created: number,
	harness: string?,
	agent: string?,
	model: string?,
	harness_session: string?,
	running_subagents: number?,
	side_chats: number?,
	working_side_chats: number?,
	waiting: { WaitingOn }?,
	waiting_since: number?,
	working_since: number?,
	sleep_until: number?,
	woke: number?,
	turn: string?,
	turn_fresh: boolean?,
}
export type WaitingOn = { id: string, kind: string, label: string, chat: string?, device: string?, harness_name: string?, since: number? }
export type Child = {
	id: string,
	parent: string,
	title: string,
	device: string,
	status: string?,
	updated: number,
	created: number,
	harness: string?,
	agent: string?,
	child_kind: string?,
	harness_name: string?,
	model: string?,
	since: number?,
}
export type ProjectIcon = { emoji: string?, image: string?, hue: string? }
export type Project = { id: string, name: string, device: string, path: string, git: boolean, github: string?, repository: string?, created: number?, icon: ProjectIcon?, access: string? }
export type Device = { id: string, name: string, platform: string, here: boolean, online: boolean?, seen: number?, version: string? }
export type Section = { id: string, name: string, sessions: { string }, collapsed: boolean? }
export type Places = { pinned: { string }, sections: { Section } }
export type Now = {
	state: string,
	here: string?,
	devices: { Device },
	projects: { Project },
	chats: { Chat },
	archived: { Chat },
	children: { [string]: { Child } }?,
	places: Places,
	places_ready: boolean,
}

M.now = ui.shared("sessions", {
	state = "loading",
	devices = {},
	projects = {},
	chats = {},
	archived = {},
	places = { pinned = {}, sections = {} },
	places_ready = false,
} :: Now)

M.projects = ui.computed(function(): { Project }
	return M.now:get().projects
end)
M.devices = ui.computed(function(): { Device }
	return M.now:get().devices
end)
M.places = ui.computed(function(): Places
	return M.now:get().places
end)
M.here = ui.computed(function(): string?
	return M.now:get().here
end)
M.state = ui.computed(function(): string
	return M.now:get().state
end)
M.archived = ui.computed(function(): { Chat }
	return M.now:get().archived or {}
end)

local function quietly(): (any) -> ()
	return function() end
end

function M.create(req: { [string]: any }): any
	return ui.call("sessions.create", req)
end

function M.fork(source: string, parent: string?, id: string?): any
	return ui.call("sessions.fork", { source = source, parent = parent, id = id })
end

function M.children(id: string?): { Child }
	if id == nil then
		return {}
	end
	return (M.now:get().children or {})[id] or {}
end

function M.ran_on(c: { [string]: any }): string?
	local now = M.now:get()
	local home: string? = nil
	if c.parent then
		for _, p in now.chats do
			if p.id == c.parent then
				home = p.device
				break
			end
		end
	end
	local said: { string } = {}
	if c.harness_name and c.harness_name ~= "" then
		table.insert(said, c.harness_name)
	end
	for _, d in now.devices or {} do
		if d.id == c.device then
			local away = if home then home ~= d.id else not d.here
			if away and d.name and d.name ~= "" then
				table.insert(said, d.name)
			end
			break
		end
	end
	return if #said > 0 then table.concat(said, " · ") else nil
end

function M.archive(id: string)
	ui.call("sessions.archive", id):after(function() end, quietly())
end

function M.unarchive(id: string)
	ui.call("sessions.unarchive", id):after(function() end, quietly())
end

function M.rename(id: string, title: string)
	ui.call("sessions.rename", { id = id, title = title }):after(function() end, quietly())
end

function M.rename_project(id: string, name: string)
	ui.call("sessions.rename_project", { id = id, name = name }):after(function() end, quietly())
end

function M.set_project_icon(id: string, icon: ProjectIcon?): any
	local i = icon or {}
	return ui.call("sessions.set_project_icon", { id = id, emoji = i.emoji, image = i.image, hue = i.hue })
end

-- The level a project's new tasks start with, and the widest Nemo's can have; nil for none of its own.
function M.set_project_access(id: string, access: string?): any
	return ui.call("sessions.set_project_access", { id = id, access = access })
end

function M.project_access(id: string?): string?
	for _, p in M.projects:get() do
		if p.id == id then
			return p.access
		end
	end
	return nil
end

function M.rename_project_or_say(id: string, name: string): any
	return ui.call("sessions.rename_project", { id = id, name = name })
end

function M.link(id: string): any
	return ui.call("sessions.link", id)
end
function M.delete(id: string): any
	return ui.call("sessions.delete", id)
end

function M.deleted_with(id: string): any
	return ui.call("sessions.deleted_with", id)
end

-- What a task changed in its own checkout, and what becomes of it: kept in the project, or thrown away.
function M.task_work(id: string): any
	return ui.call("tasks.work", id)
end

-- How a task whose subscription ran out stands; nil when it isn't paused.
function M.paused_task(id: string): any
	return ui.call("tasks.paused", id)
end

-- Goes on with it: now (with another agent when one is named), later once its quota is back, or never by itself.
function M.continue_task(id: string, when: string, harness: string?): any
	return ui.call("tasks.continue", { id = id, when = when, harness = harness })
end

function M.keep_task(id: string): any
	return ui.call("tasks.keep", id)
end

function M.discard_task(id: string): any
	return ui.call("tasks.discard", id)
end

function M.collapse(id: string, folded: boolean)
	ui.invoke("sessions.collapse", { id = id, collapsed = folded })
end

function M.seen(id: string)
	ui.invoke("sessions.seen", id)
end

function M.sleep(id: string, until_at: number?): any
	return ui.call("sessions.sleep", { id = id, ["until"] = until_at })
end

function M.stop(id: string): any
	return ui.call("chat.interrupt", id)
end

function M.stop_waiting(id: string): any
	return ui.call("chat.stop_waiting", id)
end

function M.place(places: Places)
	ui.invoke("sessions.places", places)
end

function M.computers(devices: { Device }?, computers_only: boolean?): { Device }
	local out: { Device } = {}
	for _, d in devices or {} do
		local phone = d.platform == "ios" or d.platform == "android"
		if not (computers_only and phone) then
			table.insert(out, if d.here then 1 else #out + 1, d)
		end
	end
	return out
end

return M
