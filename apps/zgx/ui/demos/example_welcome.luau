local kit = require("@demos/example_kit")
local welcome = require("@screens/onboarding/welcome")

return {
	id = "ex_welcome",
	title = "Welcome",
	about = "Setup's first screen, as the app draws it: two words, three lines on what Helm does, and the way on.",
	demo = function()
		return kit.stage { w = 680, h = 500, welcome.screen { on_start = function() end } }
	end,
}
