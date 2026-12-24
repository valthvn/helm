require("./settings_stub")
require("@app/screens/settings/chimes")
local api = require("@account/nemo") :: any
local host = require("@app/screens/settings/host") :: any

api.tells = function(_ids: { string }): any
	return {
		after = function(_, ok: (any) -> ())
			ok({})
		end,
	}
end
for id, change in { always = { background_only = false }, off = { desktop = false } } :: { [string]: any } do
	ui.command {
		id = `fixture.banners_{id}`,
		title = `Fixture: notifications {id}`,
		run = function()
			host.call("notifications.set", change)
		end,
	}
end

return ui.column {}
