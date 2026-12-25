-- A Bot's Routines in both layouts: what each one does, when it runs in plain words, its
-- on/off switch, and running it now.

local ds = require("@ds")
local dots = require("@ds/dots")
local locale = require("@ds/locale")
local bots = require("@account/bots")
local format = require("@app/screens/bots/format")

local M = {}

local function said(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

local function failed(routine_id: string, err: any)
	ds.toast.show {
		key = `bot-routine-{routine_id}`,
		tone = "danger",
		title = locale.s("bots.routine.last_failed"),
		body = said(err),
	}
end

local RoutineSwitch = ui.component(function(props: { routine_id: string, enabled: () -> boolean }): Node
	local on = ui.use_state(props.enabled())
	local seen = ui.use_state(props.enabled())
	ui.effect(function()
		local want = props.enabled()
		if seen:get() ~= want then
			seen:set(want)
			on:set(want)
		end
	end)
	return ds.Switch {
		value = on,
		label = ui.t("bots.routine.enabled"),
		on_change = function(value: boolean)
			bots.set_routine_enabled(props.routine_id, value):after(function() end, function(err: any)
				on:set(seen:peek())
				failed(props.routine_id, err)
			end)
		end,
	}
end)

local function run_button(routine_id: string, enabled: () -> boolean, paused: () -> boolean): Node
	return ds.Button {
		ui.t("bots.routine.run_now"),
		id = `bot-routine-run-{routine_id}`,
		tone = "secondary",
		size = "sm",
		disabled = function(): boolean
			return not enabled() or paused()
		end,
		on_click = function()
			bots.run_now(routine_id):after(function() end, function(err: any)
				failed(routine_id, err)
			end)
		end,
	}
end

local function add_routine(bot_id: string, add: boolean?)
	local bot = bots.by_id(bot_id)
	if not bot then
		return
	end
	local ok, form = pcall(require, "@app/screens/bots/form")
	if ok and form and form.edit then
		form.edit(bot, { add_routine = add == true })
	end
end

local function list_of(bot_id: string): State<{ bots.Routine }>
	return ui.computed(function(): { bots.Routine }
		return bots.routines_of(bot_id)
	end)
end

local function each_routine(list: State<{ bots.Routine }>, row: (item: bots.Routine, at: number, now: State<bots.Routine>, first: () -> boolean) -> Node): Node
	return ui.each(list, function(routine: bots.Routine, at: number, now: State<bots.Routine>): Node
		return row(routine, at, now, function(): boolean
			return list:get()[1] ~= nil and list:get()[1].id == routine.id
		end)
	end, {
		key = function(routine: bots.Routine): string
			return routine.id
		end,
		w_full = true,
	})
end

function M.Panel(bot_id: string, paused: () -> boolean): Node
	local list = list_of(bot_id)
	local loaded = ui.computed(function()
		bots.now:get()
		return bots.by_id(bot_id) ~= nil
	end)
	return ui.column {
		w_full = true,
		gap = "$space.3",
		ui.show(function(): boolean
			return loaded:get() and #list:get() == 0
		end, ui.text {
			locale.t("bots.routine.none"),
			literal = true,
			text_size = "$font.size.lg",
			line_height = 21,
			color = "$text.tertiary",
		}),
		each_routine(list, function(routine: bots.Routine, _at, now: State<bots.Routine>): Node
			local function it(): bots.Routine
				return now:get()
			end
			return ui.column {
				id = `bot-panel-routine-{routine.id}`,
				w_full = true,
				gap = "$space.1",
				ui.row {
					w_full = true,
					gap = "$space.2",
					items = "start",
					ui.text {
						function(): string
							return it().instruction
						end,
						literal = true,
						grow = 1,
						min_w = 0,
						wrap = true,
						text_size = "$font.size.lg",
						line_height = 21,
						color = "$text.primary",
					},
					ui.text {
						function(): string
							local r = it()
							return format.routine_time(r.when, r.next_at)
						end,
						literal = true,
						shrink = 0,
						font = "$font.mono",
						text_size = "$font.size.sm",
						color = "$text.secondary",
						tabular = true,
					},
				},
				ui.text {
					function(): string
						return format.routine_when(it().when)
					end,
					literal = true,
					wrap = true,
					text_size = "$font.size.sm",
					line_height = "$font.line.sm",
					color = "$text.tertiary",
				},
				ui.row {
					w_full = true,
					gap = "$space.2",
					items = "center",
					RoutineSwitch {
						routine_id = routine.id,
						enabled = function(): boolean
							return it().enabled
						end,
					},
					ui.div { grow = 1 },
					run_button(routine.id, function()
						return it().enabled
					end, paused),
				},
			}
		end),
	}
end

function M.Page(bot_id: string): Node
	local list = list_of(bot_id)
	local paused = ui.computed(function(): boolean
		local bot = bots.by_id(bot_id)
		return bot ~= nil and bot.paused
	end)
	return ui.column {
		id = "bot-routines-page",
		w_full = true,
		gap = "$space.3",
		ui.row {
			w_full = true,
			items = "center",
			gap = "$space.2",
			ui.text {
				locale.t("bots.tab.routines"),
				literal = true,
				grow = 1,
				text_size = "$font.size.lg",
				weight = "$font.weight.semibold",
				color = "$text.primary",
			},
			ds.Button {
				locale.t("bots.form.add_routine"),
				id = "bot-routines-add",
				tone = "secondary",
				size = "sm",
				on_click = function()
					add_routine(bot_id, true)
				end,
			},
		},
		ui.show(function(): boolean
			return #list:get() == 0
		end, ui.text {
			locale.t("bots.routine.none"),
			literal = true,
			text_size = "$font.size.md",
			color = "$text.tertiary",
		}),
		ui.show(function(): boolean
			return #list:get() > 0
		end, ui.column {
			w_full = true,
			dots.Rule(),
			each_routine(list, function(routine: bots.Routine, _at, now: State<bots.Routine>, first: () -> boolean): Node
				local function it(): bots.Routine
					return now:get()
				end
				return ui.column {
					id = `bot-routine-{routine.id}`,
					w_full = true,
					gap = "$space.2",
					py = "$space.3",
					ui.show(function(): boolean
						return not first()
					end, dots.Rule()),
					ui.text {
						function(): string
							return it().instruction
						end,
						literal = true,
						wrap = true,
						text_size = "$font.size.lg",
						line_height = 21,
						weight = "$font.weight.medium",
						color = "$text.primary",
					},
					ui.row {
						w_full = true,
						gap = "$space.3",
						items = "center",
						ui.text {
							function(): string
								return format.routine_when(it().when)
							end,
							literal = true,
							grow = 1,
							min_w = 0,
							wrap = true,
							text_size = "$font.size.md",
							color = "$text.secondary",
						},
						ui.text {
							function(): string
								local r = it()
								return format.routine_time(r.when, r.next_at)
							end,
							literal = true,
							shrink = 0,
							font = "$font.mono",
							text_size = "$font.size.sm",
							color = "$text.tertiary",
							tabular = true,
						},
					},
					ui.row {
						w_full = true,
						gap = "$space.2",
						items = "center",
						RoutineSwitch {
							routine_id = routine.id,
							enabled = function(): boolean
								return it().enabled
							end,
						},
						ui.div { grow = 1 },
						run_button(routine.id, function()
							return it().enabled
						end, function()
							return paused:get()
						end),
					},
				}
			end),
		}),
	}
end

return M
