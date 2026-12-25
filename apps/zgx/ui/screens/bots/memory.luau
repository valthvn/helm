-- What a Bot remembers, read and removed by the person. The engine's BotMemory RPC is the
-- person's own path; a Bot's remember/forget tools stay private to the Bot.

local ds = require("@ds")
local locale = require("@ds/locale")
local bots = require("@account/bots")

local M = {}

local lines = ui.state("bot_memory_lines", {} :: { [string]: { string } })
local loading = ui.state("bot_memory_loading", {} :: { [string]: boolean })
local errors = ui.state("bot_memory_errors", {} :: { [string]: string })

local function said(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

local function put(state: State<{ [string]: any }>, key: string, value: any)
	local now = table.clone(state:peek())
	now[key] = value
	state:set(now)
end

function M.lines(bot_id: string): { string }?
	return lines:get()[bot_id]
end

function M.error(bot_id: string): string
	return errors:get()[bot_id] or ""
end

function M.load(bot_id: string, force: boolean?)
	if loading:peek()[bot_id] or (not force and lines:peek()[bot_id] ~= nil) then
		return
	end
	put(loading, bot_id, true)
	if errors:peek()[bot_id] then
		put(errors, bot_id, nil)
	end
	bots.memory(bot_id):after(function(answer: any)
		put(loading, bot_id, nil)
		local found = if type(answer) == "table" and type(answer.lines) == "table" then table.clone(answer.lines) else {}
		put(lines, bot_id, found)
	end, function(err: any)
		put(loading, bot_id, nil)
		put(errors, bot_id, said(err))
	end)
end

function M.forget(bot_id: string, text: string, done: ((boolean) -> ())?)
	bots.memory(bot_id, text):after(function(answer: any)
		local found = if type(answer) == "table" and type(answer.lines) == "table" then table.clone(answer.lines) else {}
		put(lines, bot_id, found)
		put(errors, bot_id, nil)
		if done then
			done(true)
		end
	end, function(err: any)
		local why = said(err)
		put(errors, bot_id, why)
		if done then
			done(false)
		end
	end)
end

local function lines_view(bot_id: string): Node
	local list = ui.computed(function(): { string }
		return lines:get()[bot_id] or {}
	end)
	local loaded = ui.computed(function(): boolean
		return lines:get()[bot_id] ~= nil
	end)
	local waiting = ui.computed(function(): boolean
		return loading:get()[bot_id] == true and not loaded:get()
	end)
	local failed = ui.computed(function(): string
		return errors:get()[bot_id] or ""
	end)
	local chosen = ui.use_state(nil :: string?)
	local confirm_open = ui.use_state(false)

	local function ask(text: string)
		chosen:set(text)
		confirm_open:set(true)
	end
	local function confirm()
		local text = chosen:peek()
		confirm_open:set(false)
		if text then
			M.forget(bot_id, text)
		end
	end

	return ui.column {
		w_full = true,
		gap = "$space.2",
		ui.show(waiting, ui.text {
			locale.t("bots.memory.loading"),
			literal = true,
			w_full = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
		ui.show(function(): boolean
			return failed:get() ~= ""
		end, ui.text {
			function(): string
				return failed:get()
			end,
			id = `bot-memory-error-{bot_id}`,
			role = "alert",
			literal = true,
			w_full = true,
			wrap = true,
			text_size = "$font.size.md",
			color = "$danger",
		}),
		ui.show(function(): boolean
			return loaded:get() and #list:get() == 0
		end, ui.text {
			locale.t("bots.memory.empty"),
			literal = true,
			w_full = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
		ui.show(function(): boolean
			return loaded:get() and #list:get() > 0
		end, ui.column {
			w_full = true,
			gap = "$space.1",
			ui.each(list, function(line: string, i: number): Node
				return ui.row {
					id = `bot-memory-line-{bot_id}-{i}`,
					w_full = true,
					min_h = 30,
					gap = "$space.2",
					items = "start",
					ui.text {
						line,
						literal = true,
						grow = 1,
						min_w = 0,
						wrap = true,
						text_size = "$font.size.md",
						line_height = "$font.line.md",
						color = "$text.primary",
					},
					ds.IconButton {
						id = `bot-memory-remove-{bot_id}-{i}`,
						icon = "trash-bin-minimalistic",
						label = ui.t("bots.memory.remove"),
						size = "sm",
						tone = "quiet",
						on_click = function()
							ask(line)
						end,
					},
				}
			end, {
				key = function(line: string): string
					return line
				end,
				w_full = true,
			}),
		}),
		ds.Dialog {
			open = confirm_open,
			title = ui.t("bots.memory.remove_title"),
			body = ui.t("bots.memory.remove_body"),
			tone = "danger",
			confirm = { label = ui.t("bots.memory.confirm"), on_click = confirm },
		},
	}
end

function M.Page(bot_id: string): Node
	ui.effect(function()
		M.load(bot_id)
	end)
	return ui.column {
		id = "bot-memory-page",
		w_full = true,
		gap = "$space.3",
		ui.text {
			locale.t("bots.panel.memory"),
			literal = true,
			text_size = "$font.size.lg",
			weight = "$font.weight.semibold",
			color = "$text.primary",
		},
		lines_view(bot_id),
	}
end

function M.Manage(bot_id: string, open: State<boolean>): Node
	ui.effect(function()
		if open:get() then
			M.load(bot_id)
		end
	end)
	return ds.Dialog {
		open = open,
		title = ui.t("bots.panel.memory"),
		size = "md",
		cancel = ui.t("common.close"),
		ui.column {
			w_full = true,
			gap = "$space.2",
			lines_view(bot_id),
		},
	}
end

return M
