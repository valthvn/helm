-- The Bot screens behind the left column: their Mood-style Faces tabs, the Messages inspector,
-- Routines and memory. Opening a Bot always goes through its ordinary conversation route.

local route = require("@app/screens/shell/route")
local Panel = require("@app/screens/bots/panel")
local Routines = require("@app/screens/bots/routines")
local Memory = require("@app/screens/bots/memory")

local M = {}

M.tab = ui.state("bot_tab", "conversation")

function M.open(chat_id: string)
	route.open_session(chat_id)
end

function M.edit(bot: any, opts: any?)
	local ok, form = pcall(require, "@app/screens/bots/form")
	if ok and form and form.edit then
		form.edit(bot, opts)
	end
end

function M.new()
	local ok, form = pcall(require, "@app/screens/bots/form")
	if ok and form and form.open then
		form.open()
	end
end

M.Panel = Panel.Panel
M.Routines = Routines.Page
M.Memory = Memory.Page

return M
