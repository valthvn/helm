local locale = require("@ds/locale")

ui.locale:set("fr")

local function at(hour: number, min: number): number
	local utc = os.time({ year = 2026, month = 12, day = 24, hour = hour, min = min, sec = 0 })
	return utc - (os.time(os.date("*t", utc) :: any) - utc)
end

local function said(name: string, hour: number, min: number): any
	return ui.text {
		function()
			return `{name} {locale.clock(at(hour, min))}`
		end,
	}
end

return ui.column {
	said("nuit", 0, 5),
	said("matin", 9, 30),
	said("midi", 12, 0),
	said("soir", 17, 45),
}
