local state = require("@screens/onboarding/state")
local actions = require("@screens/onboarding/actions")

local function walk(from: state.Step, move: () -> ()): string
	state.step:set(from)
	local seen = { from :: string }
	for _ = 1, 6 do
		local before = state.step:peek()
		move()
		if state.step:peek() == before then
			break
		end
		table.insert(seen, state.step:peek())
	end
	return table.concat(seen, " ")
end

local function dots(): string
	local out = {}
	for _, step in state.STEPS do
		local n, count = state.position(step)
		table.insert(out, `{n or "-"}/{count}`)
	end
	return table.concat(out, " ")
end

return ui.column {
	ui.text { id = "start", state.step:peek() :: string },
	ui.text { id = "forward", walk("welcome", actions.next) },
	ui.text { id = "back", walk("project", actions.back) },
	ui.text { id = "dots", dots() },
}
