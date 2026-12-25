-- How the main window is laid out, as chosen: the sidebar collapsed away (kept across launches), and each session's panel open or not.

local route = require("@app/screens/shell/route")
local prefs = require("@app/screens/settings/prefs")

local M = {}

M.rail = false

M.collapsed = ui.persist("shell_collapsed", false)
M.panels = ui.state("shell_panel_open", {} :: { [string]: boolean })
M.expanded_panels = ui.state("shell_panel_expanded", {} :: { [string]: boolean })
local function owner(c: any): string?
	if c.name == "plugin" and c.plugin and c.page then
		return `page:{c.plugin}/{c.page}`
	end
	if c.name == "home" then
		return "home"
	end
	return if c.name == "session" then c.session else nil
end
local function session(): string?
	return owner(route.chat:get())
end
local split_grouped = ui.shared("split.grouped", {} :: { string })
local function sharing(id: string, peek: boolean?): { string }
	local g = if peek then split_grouped:peek() else split_grouped:get()
	if table.find(g, id) then
		return g
	end
	return { id }
end
-- A task's panel starts open, on Preview, until it is closed there; the other pages' start closed.
local function starts_open(id: string): boolean
	return id ~= "home"
		and not route.is_nemo(id)
		and not route.is_bot(id)
		and string.sub(id, 1, 5) ~= "page:"
		and prefs.open_panel_with_task:get() == true
end
M.files = ui.computed(function(): boolean
	local id = session()
	if id == nil then
		return false
	end
	local open = M.panels:get()
	for _, member in sharing(id) do
		local was = open[member]
		if was == true or (was == nil and starts_open(member)) then
			return true
		end
	end
	return false
end)
function M.set_files(on: boolean)
	local id = owner(route.chat:peek())
	if not id then
		return
	end
	local members = sharing(id, true)
	local was_open = M.files:peek()
	local now = table.clone(M.panels:peek())
	for _, member in members do
		now[member] = if on then true elseif starts_open(member) then false else nil
	end
	M.panels:set(now)
	if not on then
		for _, member in members do
			if M.expanded_panels:peek()[member] then
				M.expanded_panels:set_key(member, nil)
			end
		end
	else
		require("@app/screens/shell/fit").panel_opened(was_open)
	end
end
function M.toggle_files()
	M.set_files(not M.files:peek())
end
M.expanded = ui.computed(function(): boolean
	local id = session()
	return id ~= nil and M.files:get() and M.expanded_panels:get()[id] == true
end)
function M.toggle_expanded()
	local id = owner(route.chat:peek())
	if not id or not M.files:peek() then
		return
	end
	M.expanded_panels:set_key(id, if M.expanded:peek() then nil else true)
end
M.sidebar_shown = ui.state("shell_sidebar_shown", 0)
M.seam_reset = ui.state("shell_seam_reset", 0)
M.palette = ui.state("shell_palette_open", false)
M.add_project = ui.state("shell_add_project_open", false)

return M
