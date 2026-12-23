--!strict

local M = {}

export type Author = { kind: string, username: string? }
export type Item = {
	id: string,
	name: string,
	version: string,
	description: string?,
	author: Author,
	status: string,
	permissions: { string },
	allowed: { string },
	ask: { string },
	ui: { change: { string }?, replace: { string }? }?,
	tools: { any }?,
	mcp: boolean?,
	error: string?,
	own: boolean?,
	hash: string?,
	failed: string?,
	source: { kind: string, url: string?, ref: string? }?,
	update: { version: string, added: { string }, removed: { string }, refused: string? }?,
}
export type Now = {
	state: string,
	replaced: { string }?,
	dirs: { plugins: string?, templates: string? }?,
	list: { Item },
}

M.now = ui.shared("plugins", { state = "loading", list = {} } :: Now)

M.list = ui.computed(function(): { Item }
	return M.now:get().list or {}
end)

M.waiting = ui.computed(function(): number
	local n = 0
	for _, p in M.now:get().list or {} do
		if p.status == "pending" or p.status == "tampered" then
			n += 1
		end
	end
	return n
end)

function M.review(id: string)
	ui.invoke("plugins.review", id)
end

function M.set_off(id: string, off: boolean): any
	return ui.call("plugins.set_off", { id = id, off = off })
end

function M.remove(id: string): any
	return ui.call("plugins.remove", id)
end

function M.new_plugin(name: string): any
	return ui.call("plugins.new", name)
end

function M.install(from: { path: string?, url: string? }): any
	return ui.call("plugins.install", from)
end

function M.update(id: string): any
	return ui.call("plugins.update", id)
end

function M.check_updates(): any
	return ui.call("plugins.check_updates")
end

function M.open_folder(id: string?)
	ui.invoke("plugins.open_folder", id or ui.null)
end

return M
