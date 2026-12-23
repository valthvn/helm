export type Step = "welcome" | "appearance" | "providers" | "done"
export type Appearance = "system" | "dark" | "light"

local M = {}

M.STEPS = { "welcome", "appearance", "providers", "done" } :: { Step }

local start = ui.shared("onboarding.start", "welcome"):peek() :: Step
M.step = ui.state("step", start)

local visits = require("@app/screens/visits").new("onboarding", function(): string?
	return M.step:get()
end)
M.visit = visits.visit
M.once_a_visit = visits.once
M.ask_until_answered = visits.ask_until_answered
M.answered = visits.answered
M.answer = visits.answer
M.appearance = ui.persist("appearance", "system" :: Appearance)

function M.position(step: Step): (number?, number)
	local at = table.find(M.STEPS, step) or 1
	return if at > 1 then at - 1 else nil, #M.STEPS - 1
end

return M
