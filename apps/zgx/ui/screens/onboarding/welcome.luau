local ds = require("@ds")
local Captain = require("@ds/captain").Captain
local language = require("@app/screens/language")
local Onboarding = ds.Onboarding

local M = {}

local LINES = {
	ui.t("onboarding.welcome.lines.nemo"),
	ui.t("onboarding.welcome.lines.agents"),
	ui.t("onboarding.welcome.lines.account"),
}
local PORTRAIT, MEASURE = 212, 320

function M.screen(props: { on_start: () -> () }): Node
	local lines: { Node } = {}
	for _, l in LINES do
		table.insert(lines, ui.text { l, text_size = "$font.size.lg", line_height = "$font.line.lg", color = "$text.secondary", wrap = true })
	end
	return Onboarding.Step {
		center = true,
		lead = ds.Select {
			value = language.chosen,
			options = language.options,
			name = ui.t("onboarding.welcome.language"),
			w = 200,
		},
		continue = { label = ui.t("onboarding.welcome.start") :: any, on_click = props.on_start },
		ui.row {
			items = "center",
			justify = "center",
			gap = "$space.8",
			Captain { id = "welcome-nemo", size = PORTRAIT, large = true, decorative = true },
			ui.column {
				id = "copy",
				max_w = MEASURE,
				gap = "$space.5",
				ds.Text { ui.t("onboarding.welcome.title"), style = "display", heading = 1, wrap = true },
				ui.column { w_full = true, gap = "$space.2", table.unpack(lines) },
			},
		},
	}
end

return M
