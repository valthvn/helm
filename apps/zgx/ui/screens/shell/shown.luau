-- What Nemo puts before the person, and the preview of a task that finished: opened in the right panel when they are with Nemo or in that task, offered to them anywhere else.

local ds = require("@ds")
local locale = require("@ds/locale")
local api = require("@account/nemo")
local route = require("@app/screens/shell/route")
local boundary = require("@app/screens/shell/boundary")
local prefs = require("@app/screens/settings/prefs")

local M = {}

-- The last one dealt with: a script loaded again doesn't show it twice.
local seen = ui.state("nemo_shown_seen", 0)

local function open(it: api.Shown, chat: string)
	local panel: any = boundary.load("@app/screens/panel")
	if not panel then
		return
	end
	if it.what == "file" and it.path then
		panel.open_file(chat, it.path, nil, if it.line then { line = it.line, column = 1 } else nil)
	elseif it.what == "changes" then
		panel.open_changes(chat)
	elseif it.url then
		panel.show_page(chat, it.url)
	end
end

-- The preview of a task that finished comes without a word, and never takes the place of one already open.
local function finished(it: api.Shown, here: string?)
	local panel: any = boundary.load("@app/screens/panel")
	if not panel or not it.url or not it.task then
		return
	end
	local chat = if route.is_nemo(here) and it.byNemo then here :: string else it.task
	panel.show_page(chat, it.url, { quiet = true, keep_closed = prefs.open_panel_with_task:peek() ~= true })
end

local function show(it: api.Shown)
	local here = route.chat:peek().session
	local id = if type(here) == "table" then here.id else here
	if it.finished then
		finished(it, id)
		return
	end
	-- A task's files and changes are seen in that task; a page or a preview beside whatever is in front.
	local own = if it.url then nil else it.task
	local with_nemo = route.is_nemo(id)
	if with_nemo or (id ~= nil and id == it.task) then
		local chat = own or id :: string
		route.open_session(chat)
		open(it, chat)
		return
	end
	ds.toast.show {
		key = "nemo-shown",
		title = locale.s(`shell.shown.{it.what}`, { title = it.title }),
		action = {
			label = locale.s("shell.shown.see"),
			run = function()
				local now = route.chat:peek().session
				local chat = it.task or (if type(now) == "table" then now.id else now)
				if chat then
					route.open_session(chat)
					open(it, chat)
				end
			end,
		},
	}
end

ui.effect(function()
	local list = api.shown:get()
	ui.after(0, function()
		for _, it in list do
			if it.n > seen:peek() then
				seen:set(it.n)
				show(it)
			end
		end
	end)
end)

return M
