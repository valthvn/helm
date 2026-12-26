-- Creating and editing a Bot: its name, face, mission, project, agent and model (the existing
-- model picker), and its Routines. Pause, resume and confirmed delete live here too.

local ds = require("@ds")
local control = require("@ds/control")
local dots = require("@ds/dots")
local locale = require("@ds/locale")
local bots = require("@account/bots")
local sessions = require("@account/sessions")
local store = require("@app/screens/chat/store")
local route = require("@app/screens/shell/route")
local face = require("@ds/bot_face")

local M = {}

local DAYS = { "mon", "tue", "wed", "thu", "fri", "sat", "sun" }
local DAY_NUMBER = { mon = "2", tue = "3", wed = "4", thu = "5", fri = "6", sat = "7", sun = "1" }
local MAX_ROUTINES = 32

local function all_days(): { [string]: boolean }
	local out: { [string]: boolean } = {}
	for _, day in DAYS do
		out[day] = true
	end
	return out
end

local open = ui.state("bot_form_open", false)
local bot_id = ui.state("bot_form_bot_id", nil :: string?)
local name = ui.state("bot_form_name", "")
local chosen_face = ui.state("bot_form_face", face.DEFAULT)
local mission = ui.state("bot_form_mission", "")
local project = ui.state("bot_form_project", "none")
local harness = ui.state("bot_form_harness", "claude-code")
local model = ui.state("bot_form_model", nil :: string?)
local effort = ui.state("bot_form_effort", nil :: string?)
local fill_default_model = ui.state("bot_form_fill_default_model", false)
local busy = ui.state("bot_form_busy", false)
local error_text = ui.state("bot_form_error", "")
local delete_open = ui.state("bot_form_delete_open", false)

local routine_count = ui.state("bot_form_routine_count", 0)
local slots: { { [string]: any } } = {}
for i = 1, MAX_ROUTINES do
	slots[i] = {
		instruction = ui.state(`bot_form_routine_{i}_instruction`, ""),
		enabled = ui.state(`bot_form_routine_{i}_enabled`, true),
		mode = ui.state(`bot_form_routine_{i}_mode`, "every"),
		minutes = ui.state(`bot_form_routine_{i}_minutes`, 10),
		hour = ui.state(`bot_form_routine_{i}_hour`, 8),
		minute = ui.state(`bot_form_routine_{i}_minute`, 0),
		days = ui.state(`bot_form_routine_{i}_days`, all_days()),
	}
end

local slot_ids: { string? } = {}
local slot_original: { { instruction: string, when: bots.When, enabled: boolean }? } = {}
local removed_ids: { string } = {}

local function said(err: any): string
	return if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
end

local function copy_when(when: bots.When): bots.When
	if when.kind == "every" then
		return { kind = "every", minutes = when.minutes }
	end
	return { kind = "weekly", weekdays = table.clone(when.weekdays or {}), hour = when.hour, minute = when.minute or 0 }
end

local function when_key(when: bots.When): string
	if when.kind == "every" then
		return `every:{when.minutes}`
	end
	local days: { string } = {}
	for _, day in DAYS do
		if table.find(when.weekdays or {}, day) then
			table.insert(days, day)
		end
	end
	return `weekly:{table.concat(days, ",")}:{when.hour}:{when.minute or 0}`
end

local function reset_slot(i: number)
	local slot = slots[i]
	slot.instruction:set("")
	slot.enabled:set(true)
	slot.mode:set("every")
	slot.minutes:set(10)
	slot.hour:set(8)
	slot.minute:set(0)
	slot.days:set(all_days())
	slot_ids[i] = nil
	slot_original[i] = nil
end

local function load_slot(i: number, routine: bots.Routine)
	local slot = slots[i]
	local when = routine.when
	slot.instruction:set(routine.instruction)
	slot.enabled:set(routine.enabled)
	slot.mode:set(when.kind)
	slot.minutes:set(if when.kind == "every" then when.minutes else 10)
	slot.hour:set(if when.kind == "weekly" then when.hour else 8)
	slot.minute:set(if when.kind == "weekly" then when.minute or 0 else 0)
	local days = all_days()
	if when.kind == "weekly" then
		for _, day in DAYS do
			days[day] = false
		end
		for _, day in when.weekdays do
			days[day] = true
		end
	end
	slot.days:set(days)
	slot_ids[i] = routine.id
	slot_original[i] = { instruction = routine.instruction, when = copy_when(when), enabled = routine.enabled }
end

local function add_slot()
	local count = routine_count:peek()
	if count >= MAX_ROUTINES then
		return
	end
	reset_slot(count + 1)
	routine_count:set(count + 1)
end

local function remove_slot(at: number)
	local count = routine_count:peek()
	if at < 1 or at > count then
		return
	end
	local removed = slot_ids[at]
	if removed then
		table.insert(removed_ids, removed)
	end
	for i = at, count - 1 do
		local here, next_slot = slots[i], slots[i + 1]
		for _, key in { "instruction", "enabled", "mode", "minutes", "hour", "minute", "days" } do
			here[key]:set(next_slot[key]:peek())
		end
		slot_ids[i], slot_original[i] = slot_ids[i + 1], slot_original[i + 1]
	end
	reset_slot(count)
	routine_count:set(count - 1)
end

local function picker_model(harness_id: string, raw: string?): string?
	if not raw or raw == "" then
		return nil
	end
	for _, item in store.catalog:peek().models :: { any } do
		if item.harness == harness_id and item.value == raw then
			return item.value
		end
	end
	local prefixed = `{harness_id}/{raw}`
	for _, item in store.catalog:peek().models :: { any } do
		if item.harness == harness_id and item.value == prefixed then
			return item.value
		end
	end
	return prefixed
end

local function raw_model(harness_id: string, chosen: string?): string?
	if not chosen or chosen == "" then
		return nil
	end
	local prefix = `{harness_id}/`
	if string.sub(chosen, 1, #prefix) == prefix then
		return string.sub(chosen, #prefix + 1)
	end
	return chosen
end

-- A Bot asks before it acts, so only the agents that can ask are offered.
local function asks(h: any): boolean
	return h.access == nil or table.find(h.access, "supervised") ~= nil
end

local function asking_agents(): { any }
	local out: { any } = {}
	for _, h in store.catalog:get().harnesses :: { any } do
		if asks(h) then
			table.insert(out, h)
		end
	end
	return out
end

local function starting_harness(): string
	for _, h in store.catalog:peek().harnesses :: { any } do
		if asks(h) and h.id then
			return h.id
		end
	end
	return "claude-code"
end

local function catalog_default(harness_id: string): any?
	local first: any = nil
	for _, item in store.catalog:get().models :: { any } do
		if item.harness == harness_id then
			if item.default then
				return item
			end
			first = first or item
		end
	end
	return first
end

local function reset_form()
	bot_id:set(nil)
	name:set("")
	chosen_face:set(face.DEFAULT)
	mission:set("")
	project:set("none")
	harness:set(starting_harness())
	model:set(nil)
	effort:set(nil)
	fill_default_model:set(false)
	busy:set(false)
	error_text:set("")
	delete_open:set(false)
	routine_count:set(0)
	removed_ids = {}
	for i = 1, MAX_ROUTINES do
		reset_slot(i)
	end
end

local function close()
	open:set(false)
	busy:set(false)
	error_text:set("")
	delete_open:set(false)
end

local function failure(err: any)
	busy:set(false)
	local why = said(err)
	error_text:set(if why ~= "" then why else locale.s("bots.form.error.failed"))
end

function M.open()
	reset_form()
	fill_default_model:set(true)
	store.load_catalog()
	open:set(true)
end

function M.edit(bot: bots.Bot, opts: { add_routine: boolean? }?)
	reset_form()
	bot_id:set(bot.id)
	name:set(bot.name)
	chosen_face:set(bot.face)
	mission:set(bot.mission)
	project:set(bot.project_id or "none")
	harness:set(bot.harness)
	model:set(picker_model(bot.harness, bot.model))
	effort:set(bot.reasoning)
	store.load_catalog()
	local routines = bots.routines_of(bot.id)
	local count = math.min(#routines, MAX_ROUTINES)
	for i = 1, count do
		load_slot(i, routines[i])
	end
	routine_count:set(count)
	if opts and opts.add_routine and count < MAX_ROUTINES then
		add_slot()
	end
	open:set(true)
end

function M.from_task(task: sessions.Chat, request: string)
	local first = string.match(request or "", "^%s*(.-)%s*$") or ""
	local title = string.match(task.title or "", "^%s*(.-)%s*$") or ""
	local harness_id = task.harness
	if not harness_id then
		local by_agent = {
			claude = "claude-code",
			["claude-code"] = "claude-code",
			openai = "codex",
			codex = "codex",
			cursor = "cursor",
			gemini = "antigravity",
		}
		harness_id = by_agent[task.agent or ""]
		if not harness_id then
			for _, h in store.catalog:peek().harnesses :: { any } do
				if h.mark == task.agent or h.id == task.agent then
					harness_id = h.id
					break
				end
			end
		end
	end
	for _, h in store.catalog:peek().harnesses :: { any } do
		if h.id == harness_id and not asks(h) then
			harness_id = nil
			break
		end
	end
	local kept = harness_id ~= nil
	harness_id = harness_id or starting_harness()
	reset_form()
	name:set(if title ~= "" then title else first)
	mission:set(first)
	project:set(task.project or "none")
	harness:set(harness_id)
	if task.model and kept then
		model:set(picker_model(harness_id, task.model))
	else
		fill_default_model:set(true)
	end
	store.load_catalog()
	open:set(true)
end

local function routine_when(i: number): bots.When
	local slot = slots[i]
	if slot.mode:peek() == "every" then
		return { kind = "every", minutes = math.max(5, math.floor(tonumber(slot.minutes:peek()) or 5)) }
	end
	local weekdays: { string } = {}
	for _, day in DAYS do
		if slot.days:peek()[day] then
			table.insert(weekdays, day)
		end
	end
	return {
		kind = "weekly",
		weekdays = weekdays,
		hour = math.clamp(math.floor(tonumber(slot.hour:peek()) or 0), 0, 23),
		minute = math.clamp(math.floor(tonumber(slot.minute:peek()) or 0), 0, 59),
	}
end

local function collect_routines(): ({ { instruction: string, when: bots.When, enabled: boolean, id: string? } }?, string?)
	local list = {}
	for i = 1, routine_count:peek() do
		local instruction = string.match(slots[i].instruction:peek(), "^%s*(.-)%s*$") or ""
		if instruction == "" then
			return nil, locale.s("bots.form.error.routine")
		end
		local when = routine_when(i)
		if when.kind == "weekly" and #when.weekdays == 0 then
			return nil, locale.s("bots.form.error.days")
		end
		if when.kind == "every" and when.minutes < 5 then
			return nil, locale.s("bots.form.error.routine")
		end
		table.insert(list, { instruction = instruction, when = when, enabled = slots[i].enabled:peek(), id = slot_ids[i] })
	end
	return list, nil
end

local function run_tasks(tasks: { any }, done: () -> ())
	local at = 0
	local function next()
		at += 1
		local task = tasks[at]
		if not task then
			done()
			return
		end
		task(next, failure)
	end
	next()
end

local function request_for(): { [string]: any }
	local chosen = model:peek()
	local h = harness:peek()
	if chosen then
		for _, item in store.catalog:peek().models :: { any } do
			if item.value == chosen and item.harness then
				h = item.harness
				break
			end
		end
	end
	return {
		name = string.match(name:peek(), "^%s*(.-)%s*$") or "",
		face = chosen_face:peek(),
		mission = string.match(mission:peek(), "^%s*(.-)%s*$") or "",
		project_id = if project:peek() ~= "none" then project:peek() else nil,
		harness = h,
		model = raw_model(h, chosen),
		reasoning = if effort:peek() and effort:peek() ~= "" then effort:peek() else nil,
	}
end

local function apply_changes(id: string, drafts: { any }, adding: boolean, open_chat: string?)
	local tasks: { any } = {}
	if not adding then
		for _, removed in table.clone(removed_ids) do
			table.insert(tasks, function(next, fail)
				bots.delete_routine(removed):after(function()
					local at = table.find(removed_ids, removed)
					if at then
						table.remove(removed_ids, at)
					end
					next()
				end, fail)
			end)
		end
	end
	for i, draft in drafts do
		local at = i
		if draft.id then
			local old = slot_original[at]
			if not old or draft.instruction ~= old.instruction or when_key(draft.when) ~= when_key(old.when) then
				table.insert(tasks, function(next, fail)
					bots.change_routine(draft.id, draft.instruction, draft.when):after(function()
						slot_original[at] = {
							instruction = draft.instruction,
							when = copy_when(draft.when),
							enabled = if old then old.enabled else draft.enabled,
						}
						next()
					end, fail)
				end)
			end
			if not old or draft.enabled ~= old.enabled then
				table.insert(tasks, function(next, fail)
					bots.set_routine_enabled(draft.id, draft.enabled):after(function()
						if slot_original[at] then
							slot_original[at].enabled = draft.enabled
						end
						next()
					end, fail)
				end)
			end
		else
			table.insert(tasks, function(next, fail)
				bots.add_routine(id, draft.instruction, draft.when, draft.enabled):after(function(routine: any)
					if routine and type(routine) == "table" and routine.id then
						slot_ids[at] = routine.id
						slot_original[at] = {
							instruction = draft.instruction,
							when = copy_when(draft.when),
							enabled = draft.enabled,
						}
					end
					next()
				end, fail)
			end)
		end
	end
	run_tasks(tasks, function()
		busy:set(false)
		if adding then
			close()
			if open_chat then
				route.open_session(open_chat)
			end
		else
			close()
		end
	end)
end

local function submit()
	if busy:peek() then
		return
	end
	local req = request_for()
	if req.name == "" then
		error_text:set(locale.s("bots.form.error.name"))
		return
	end
	if req.mission == "" then
		error_text:set(locale.s("bots.form.error.mission"))
		return
	end
	local drafts, problem = collect_routines()
	if problem then
		error_text:set(problem)
		return
	end
	error_text:set("")
	busy:set(true)
	local id = bot_id:peek()
	if id then
		bots.change(id, req):after(function()
			apply_changes(id, drafts :: { any }, false, nil)
		end, failure)
	else
		bots.create(req):after(function(created: any)
			if type(created) ~= "table" or not created.id then
				failure("The engine didn't return the new Bot")
				return
			end
			bot_id:set(created.id)
			apply_changes(created.id, drafts :: { any }, true, created.chat_id or created.chatId)
		end, failure)
	end
end

local function toggle_paused()
	local id = bot_id:peek()
	if not id or busy:peek() then
		return
	end
	local bot = bots.by_id(id)
	local paused = not (bot ~= nil and bot.paused)
	busy:set(true)
	error_text:set("")
	bots.set_paused(id, paused):after(function()
		busy:set(false)
	end, failure)
end

local function delete_bot()
	local id = bot_id:peek()
	if not id or busy:peek() then
		return
	end
	local bot = bots.by_id(id)
	local chat_id = if bot then bot.chat_id else nil
	busy:set(true)
	error_text:set("")
	bots.delete(id):after(function()
		delete_open:set(false)
		close()
		if chat_id and route.chat:peek().session == chat_id then
			route.new_chat()
		end
	end, function(err: any)
		delete_open:set(false)
		failure(err)
	end)
end

local function toggle_day(i: number, day: string)
	local now = table.clone(slots[i].days:peek())
	now[day] = if now[day] then nil else true
	slots[i].days:set(now)
end

local function routine_editor(i: number): Node
	local slot = slots[i]
	local day_nodes: { Node } = {}
	for _, day in DAYS do
		local label = locale.s("time.weekday_short", { d = DAY_NUMBER[day] })
		table.insert(
			day_nodes,
			ui.button {
				id = `bot-form-routine-{i}-{day}`,
				role = "checkbox",
				label = locale.t("time.weekday_short", { d = DAY_NUMBER[day] }),
				checked = function(): boolean
					return slot.days:get()[day] == true
				end,
				w = 34,
				h = 26,
				p = 0,
				items = "center",
				justify = "center",
				rounded = "$radius.md",
				bg = function(): string
					return if slot.days:get()[day] then "$zeron.selected.flat.bg" else "$zeron.secondary.bg"
				end,
				hover = { bg = "$hover" },
				focus = control.ring,
				cursor = "pointer",
				on_click = function()
					toggle_day(i, day)
				end,
				ui.text {
					label,
					literal = true,
					text_size = "$font.size.sm",
					color = function(): string
						return if slot.days:get()[day] then "$text.primary" else "$text.secondary"
					end,
				},
			}
		)
	end
	return ui.column {
		id = `bot-form-routine-{i}`,
		w_full = true,
		gap = "$space.2",
		ui.show(i > 1, dots.Rule()),
		ds.TextField {
			value = slot.instruction,
			label = ui.t("bots.form.routine.instruction"),
			placeholder = ui.t("bots.form.routine.instruction_placeholder"),
			w_full = true,
		},
		ui.row {
			w_full = true,
			gap = "$space.2",
			items = "center",
			ds.Segmented {
				value = slot.mode,
				label = ui.t("bots.form.routine.when"),
				options = {
					{ value = "every", label = ui.t("bots.form.routine.every") },
					{ value = "weekly", label = ui.t("bots.form.routine.weekly") },
				} :: any,
			},
			ui.div { grow = 1 },
			ds.IconButton {
				id = `bot-form-routine-remove-{i}`,
				icon = "trash-bin-minimalistic",
				label = ui.t("bots.form.remove_routine"),
				size = "sm",
				tone = "quiet",
				on_click = function()
					remove_slot(i)
				end,
			},
		},
		ui.show(function(): boolean
			return slot.mode:get() == "every"
		end, ds.NumberStepper {
			value = slot.minutes,
			min = 5,
			max = 10080,
			step = 1,
			unit = locale.s("bots.form.routine.minutes"),
			label = ui.t("bots.form.routine.every"),
			w = 176,
		}),
		ui.show(function(): boolean
			return slot.mode:get() == "weekly"
		end, ui.column {
			w_full = true,
			gap = "$space.2",
			ui.row { gap = "$space.1", flex_wrap = true, items = "center", table.unpack(day_nodes) },
			ds.NumberStepper {
				value = slot.hour,
				min = 0,
				max = 23,
				step = 1,
				unit = locale.s("bots.form.routine.hour"),
				label = ui.t("bots.form.routine.weekly"),
				w = 140,
			},
		}),
		ui.row {
			w_full = true,
			items = "center",
			ds.Switch { value = slot.enabled, label = ui.t("bots.form.routine.enabled") },
		},
	}
end

function M.Dialog(): Node
	ui.effect(function()
		if not fill_default_model:get() or model:peek() ~= nil then
			return
		end
		local first = catalog_default(harness:get())
		if first then
			model:set(first.value)
			if first.effort then
				effort:set(first.effort)
			end
			fill_default_model:set(false)
		end
	end)
	ui.effect(function()
		local chosen = model:get()
		if not chosen then
			return
		end
		local listed = false
		for _, item in store.catalog:get().models :: { any } do
			if item.value == chosen then
				listed = true
				if item.harness and item.harness ~= harness:peek() then
					harness:set(item.harness)
				end
				break
			end
		end
		if listed then
			return
		end
		local wanted = harness:get()
		local raw = raw_model(wanted, chosen) or chosen
		for _, item in store.catalog:get().models :: { any } do
			if item.harness == wanted and (item.value == raw or item.value == `{wanted}/{raw}`) then
				model:set(item.value)
				return
			end
		end
	end)

	local face_buttons: { Node } = {}
	for _, key in face.KEYS do
		table.insert(
			face_buttons,
			ui.button {
				id = `bot-form-face-{key}`,
				role = "radio",
				label = ui.t(`bots.face.{key}`),
				checked = function(): boolean
					return chosen_face:get() == key
				end,
				w = 54,
				h = 58,
				p = 0,
				items = "center",
				justify = "center",
				rounded = "$radius.md",
				bg = function(): string
					return if chosen_face:get() == key then "$zeron.selected.flat.bg" else "#00000000"
				end,
				hover = { bg = "$hover" },
				focus = control.ring,
				cursor = "pointer",
				on_click = function()
					chosen_face:set(key)
				end,
				ds.BotFace { face = key, size = 34, decorative = true },
			}
		)
	end

	local indices = ui.computed(function(): { number }
		local out: { number } = {}
		for i = 1, routine_count:get() do
			out[i] = i
		end
		return out
	end)
	local current = ui.computed(function(): bots.Bot?
		local id = bot_id:get()
		return if id then bots.by_id(id) else nil
	end)

	return ui.column {
		ds.Dialog {
			open = open,
			title = function(): string
				local bot = current:get()
				return if bot then locale.s("bots.form.edit_title", { name = bot.name }) else locale.s("bots.form.new_title")
			end,
			size = "lg",
			hold = function(): boolean
				return busy:get()
			end,
			confirm = {
				label = function(): string
					return if bot_id:get() then locale.s("bots.form.save") else locale.s("bots.form.create")
				end,
				on_click = submit,
				busy = function(): boolean
					return busy:get()
				end,
				disabled = function(): boolean
					return busy:get()
				end,
				keep_open = true,
			},
			ui.column {
				id = "bot-form",
				w_full = true,
				gap = "$space.4",
				ui.show(function(): boolean
					return error_text:get() ~= ""
				end, ui.text {
					function(): string
						return error_text:get()
					end,
					id = "bot-form-error",
					role = "alert",
					literal = true,
					w_full = true,
					wrap = true,
					text_size = "$font.size.md",
					color = "$danger",
				}),
				ui.show(function(): boolean
					return bot_id:get() ~= nil
				end, ui.row {
					w_full = true,
					items = "center",
					gap = "$space.2",
					ds.Button {
						function(): string
							local bot = current:get()
							return if bot and bot.paused then locale.s("bots.form.resume") else locale.s("bots.form.pause")
						end,
						id = "bot-form-pause",
						tone = "secondary",
						size = "sm",
						disabled = busy,
						on_click = toggle_paused,
					},
					ui.div { grow = 1 },
					ds.Button {
						locale.t("bots.form.delete"),
						id = "bot-form-delete",
						tone = "danger",
						size = "sm",
						disabled = busy,
						on_click = function()
							delete_open:set(true)
						end,
					},
				}),
				ui.column {
					id = "bot-form-name",
					w_full = true,
					ds.TextField {
						value = name,
						label = ui.t("bots.form.name"),
						placeholder = ui.t("bots.form.name_placeholder"),
						w_full = true,
					},
				},
				ui.column {
					id = "bot-form-face",
					role = "radiogroup",
					label = ui.t("bots.form.face"),
					w_full = true,
					gap = "$space.2",
					ui.text {
						locale.t("bots.form.face"),
						literal = true,
						text_size = "$font.size.sm",
						weight = "$font.weight.medium",
						color = "$text.secondary",
					},
					ui.row { gap = "$space.1", flex_wrap = true, items = "center", table.unpack(face_buttons) },
				},
				ui.column {
					id = "bot-form-mission",
					w_full = true,
					ds.TextArea {
						value = mission,
						label = ui.t("bots.form.mission"),
						placeholder = ui.t("bots.form.mission_placeholder"),
						rows = 3,
						max_rows = 6,
						w_full = true,
					},
				},
				ui.row {
					w_full = true,
					gap = "$space.3",
					flex_wrap = true,
					items = "start",
					ui.column {
						id = "bot-form-project",
						grow = 1,
						basis = 220,
						min_w = 180,
						ds.Select {
							value = project,
							name = ui.t("bots.form.project"),
							w_full = true,
							options = function(): { any }
								local out: { any } = { { value = "none", label = locale.s("bots.form.no_project") } }
								for _, p in sessions.projects:get() do
									table.insert(out, { value = p.id, label = p.name })
								end
								return out
							end,
						},
					},
					ui.column {
						id = "bot-form-agent",
						grow = 1,
						basis = 220,
						min_w = 180,
						ds.Select {
							value = harness,
							name = ui.t("bots.form.agent"),
							w_full = true,
							on_change = function(value: string)
								if value == harness:peek() then
									return
								end
								harness:set(value)
								model:set(nil)
								effort:set(nil)
								fill_default_model:set(true)
							end,
							options = function(): { any }
								local out: { any } = {}
								local listed = false
								for _, h in asking_agents() do
									table.insert(out, { value = h.id, label = h.label, mark = h.mark, icon = h.icon })
									listed = listed or h.id == harness:get()
								end
								if not listed and harness:get() ~= "" then
									table.insert(out, { value = harness:get(), label = harness:get() })
								end
								return out
							end,
						},
					},
				},
				ui.row {
					w_full = true,
					gap = "$space.3",
					items = "start",
					ui.column {
						id = "bot-form-model",
						grow = 1,
						basis = 220,
						min_w = 180,
						ds.ModelPicker {
							model = model,
							effort = effort,
							w_full = true,
							harnesses = asking_agents,
							models = function(): any
								local agents = {}
								for _, h in asking_agents() do
									agents[h.id] = true
								end
								local out: { any } = {}
								for _, m in store.catalog:get().models :: { any } do
									if agents[m.harness] then
										table.insert(out, m)
									end
								end
								return out
							end,
							loading = function(): boolean
								return store.catalog:get().complete ~= true
							end,
							default_model = function(): string?
								local first = catalog_default(harness:get())
								return if first then first.value else nil
							end,
							model_label = function(): string?
								local chosen = model:get()
								return if chosen then raw_model(harness:get(), chosen) else nil
							end,
							label = ui.t("bots.form.model"),
							tone = "field",
							placement = { align = "start" },
						},
					},
					-- Matches the Project and Agent fields' half-row width.
					ui.div { grow = 1, basis = 220, min_w = 180 },
				},
				ui.column {
					id = "bot-form-routines",
					w_full = true,
					gap = "$space.3",
					ui.row {
						w_full = true,
						items = "center",
						gap = "$space.2",
						ui.text {
							locale.t("bots.form.routines"),
							literal = true,
							grow = 1,
							text_size = "$font.size.lg",
							weight = "$font.weight.semibold",
							color = "$text.primary",
						},
						ds.Button {
							locale.t("bots.form.add_routine"),
							id = "bot-form-add-routine",
							tone = "secondary",
							size = "sm",
							disabled = function(): boolean
								return routine_count:get() >= MAX_ROUTINES
							end,
							on_click = add_slot,
						},
					},
					ui.show(function(): boolean
						return routine_count:get() == 0
					end, ui.text {
						locale.t("bots.routine.none"),
						literal = true,
						text_size = "$font.size.md",
						color = "$text.tertiary",
					}),
					ui.each(indices, routine_editor, {
						key = function(i: number): string
							return tostring(i)
						end,
						w_full = true,
					}),
				},
			},
		},
		ds.Dialog {
			open = delete_open,
			title = ui.t("bots.form.delete_title"),
			body = ui.t("bots.form.delete_body"),
			tone = "danger",
			size = "sm",
			hold = function(): boolean
				return busy:get()
			end,
			confirm = {
				label = ui.t("bots.form.delete_confirm"),
				on_click = delete_bot,
				busy = function(): boolean
					return busy:get()
				end,
				keep_open = true,
			},
		},
	}
end

return M
