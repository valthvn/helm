-- Messages sent to a chat on another device that haven't left yet: the rows they make in the composer's queue.

local M = {}

M.LONG_WAIT = 3600

local PREFIX = "outbox:"

local function say(key: string, english: string, args: { [string]: any }?): string
	if (ui :: any) == nil then
		return english
	end
	return ui.t(`chat.outbox.{key}`, args):get()
end

function M.rows(list: { any }?, removable: boolean): { any }
	local out = {}
	for _, w in list or {} do
		if w.held and w.id then
			table.insert(out, {
				id = PREFIX .. w.id,
				text = w.text or "",
				waiting = if w.failure then say("failed", "Didn't send") else say("uploading", "Uploading…"),
				removable = removable,
			})
		end
	end
	return out
end

function M.id_of(row: string): string?
	if string.sub(row, 1, #PREFIX) == PREFIX then
		return string.sub(row, #PREFIX + 1)
	end
	return nil
end

function M.has(list: { any }?): boolean
	for _, w in list or {} do
		if w.held then
			return true
		end
	end
	return false
end

function M.age_words(secs: number): string
	if secs < 3600 then
		local n = math.max(1, secs // 60)
		return say("ago_minutes", if n == 1 then "1 minute ago" else `{n} minutes ago`, { n = n })
	elseif secs < 86400 then
		local n = secs // 3600
		return say("ago_hours", if n == 1 then "1 hour ago" else `{n} hours ago`, { n = n })
	end
	local n = secs // 86400
	return say("ago_days", if n == 1 then "1 day ago" else `{n} days ago`, { n = n })
end

return M
