local ds = require("@ds")
local Onboarding = ds.Onboarding
local actions = require("./actions")

export type Props = { on_back: () -> () }

return function(props: Props): Node
	return Onboarding.Step {
		back = Onboarding.Back { on_click = props.on_back },
		continue = { label = ui.t("onboarding.done.open_zeron") :: any, max_w = 260, on_click = actions.finish },
		Onboarding.Form {
			wide = true,
			title = ui.t("onboarding.done.title") :: any,
			body = ui.t("onboarding.done.body") :: any,
			ds.Settings.Group {
				ds.Settings.Row {
					label = ui.t("onboarding.done.local.label"),
					description = ui.t("onboarding.done.local.description"),
					lead = ui.row {
						w = 32,
						h = 32,
						shrink = 0,
						items = "center",
						justify = "center",
						rounded = "$radius.full",
						bg = "$zeron.tone.success.wash",
						color = "$zeron.tone.success.ink",
						ds.Icon { name = "check-circle", size = 16 },
					},
				},
			},
		},
	}
end
