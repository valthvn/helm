-- Plain words for Bots: their state or next time, the one-line news in Messages, and how a
-- Routine's schedule reads.

local locale = require("@ds/locale")
local bots = require("@account/bots")

local M = {}

local DAYS = { "mon", "tue", "wed", "thu", "fri", "sat", "sun" }
local DAY_NUMBER = { mon = "2", tue = "3", wed = "4", thu = "5", fri = "6", sat = "7", sun = "1" }

local function clock(hour: number, minute: number): string
	return locale.s("bots.time", { h = tostring(hour), mm = string.format("%02d", minute) })
end

local function local_time(fields: { [string]: number }): number
	local as_utc = os.time(fields :: any)
	local function offset(t: number): number
		return os.time(os.date("*t", t) :: any) - t
	end
	local guess = as_utc - offset(as_utc)
	return as_utc - offset(guess)
end

local function day_start(at: number): number
	local d = os.date("*t", math.floor(at)) :: any
	return local_time({ year = d.year, month = d.month, day = d.day, hour = 0, min = 0, sec = 0 })
end

local function days_from_today(at: number): number
	return math.floor((day_start(at) - day_start(os.time())) / 86400 + 0.5)
end

function M.time_of_day(at: number): string
	local d = os.date("*t", math.floor(at)) :: any
	return clock(d.hour, d.min)
end

function M.when_at(at: number): string
	local time = M.time_of_day(at)
	local days = days_from_today(at)
	if days == 0 then
		return locale.s("bots.today_time", { time = time })
	elseif days == 1 then
		return locale.s("bots.tomorrow_time", { time = time })
	elseif days == -1 then
		return locale.s("bots.yesterday_time", { time = time })
	end
	return locale.s("bots.date_time", { date = locale.month_day(at), time = time })
end

-- Short enough for the mono column at the right of a Messages row.
function M.next_time(at: number): string
	local time = M.time_of_day(at)
	local days = days_from_today(at)
	if days == 0 then
		return time
	elseif days == 1 then
		return locale.s("bots.tomorrow_time", { time = time })
	end
	return locale.s("bots.date_time", { date = locale.month_day(at), time = time })
end

function M.state(bot: bots.Bot): ("working" | "waiting" | "paused")?
	if bot.paused then
		return "paused"
	elseif bot.state == "working" then
		return "working"
	elseif bot.state == "waiting" then
		return "waiting"
	end
	return nil
end

function M.state_word(bot: bots.Bot): string
	local state = M.state(bot)
	if state then
		return locale.s(`bots.state.{state}`)
	end
	local at = bots.next_at(bot)
	return if at then M.next_time(at) else ""
end

function M.label(bot: bots.Bot): string
	local word = M.state_word(bot)
	return if word == "" then bot.name else `{bot.name}, {word}`
end

function M.badge(bot: bots.Bot): number?
	local state = M.state(bot)
	if state == "working" or state == "paused" then
		return nil
	end
	local unread = tonumber(bot.unread) or 0
	if unread > 0 then
		return unread
	end
	return if state == "waiting" then 1 else nil
end

function M.preview(bot: bots.Bot): string
	if bot.preview_kind == "nothing_new" then
		return locale.s("bots.marker.nothing_new")
	elseif bot.preview_kind == "waiting" then
		return locale.s("bots.marker.waiting")
	elseif bot.preview_kind == "routine" then
		return locale.s("bots.preview.routine")
	end
	local words = if type(bot.preview) == "string" and string.find(bot.preview, "%S") then bot.preview else bot.mission
	local flat = string.gsub(words, "%s+", " ")
	if string.sub(flat, 1, #"[Helm routine]") == "[Helm routine]" then
		return locale.s("bots.preview.routine")
	end
	for suffix, key in {
		["(nothing new)"] = "bots.marker.nothing_new",
		["(waiting for you)"] = "bots.marker.waiting",
	} do
		if string.sub(flat, -#suffix) == suffix then
			local before = string.match(string.sub(flat, 1, #flat - #suffix), "^(.-)%s*$") or ""
			return if before == "" then locale.s(key) else before
		end
	end
	return flat
end

local function days(when: bots.When): string?
	if when.kind ~= "weekly" then
		return nil
	end
	if #when.weekdays >= 7 then
		return nil
	end
	local chosen: { string } = {}
	for _, day in DAYS do
		if table.find(when.weekdays, day) then
			table.insert(chosen, locale.s("time.weekday_short", { d = DAY_NUMBER[day] }))
		end
	end
	return if #chosen > 0 then table.concat(chosen, ", ") else nil
end

function M.routine_when(when: bots.When): string
	if when.kind == "every" then
		local minutes = tonumber(when.minutes) or 5
		if minutes >= 60 and minutes % 60 == 0 then
			return locale.s("bots.routine.every_hours", { n = tostring(minutes // 60) })
		end
		return locale.s("bots.routine.every_minutes", { n = tostring(minutes) })
	end
	local at = clock(tonumber(when.hour) or 0, tonumber(when.minute) or 0)
	local named = days(when)
	if not named then
		return locale.s("bots.routine.daily", { time = at })
	end
	return locale.s("bots.routine.weekly", { days = named, time = at })
end

function M.routine_time(when: bots.When, next_at: number?): string
	if when.kind == "weekly" then
		return clock(tonumber(when.hour) or 0, tonumber(when.minute) or 0)
	end
	return if next_at then M.time_of_day(next_at) else ""
end

return M
