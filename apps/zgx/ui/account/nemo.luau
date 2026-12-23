-- Nemo's conversation, and the agent it runs on (the engine's OpenNemo, GetNemoBrain and SetNemoBrain).

local M = {}

export type Brain = { harness: string, model: string?, reasoning: string? }
export type Brains = { chosen: Brain?, next: Brain? }

-- Something Nemo can't do without the person's word (zeron_proto::nemo::Approval).
export type Ask = { id: string, what: string, target: string, title: string, detail: string? }

M.asks = ui.shared("nemo.asks", {} :: { Ask })

function M.answer(id: string, allow: boolean): any
	return ui.call("nemo.answer", { id = id, allow = allow })
end

function M.open(fresh: boolean?): any
	return ui.call("nemo.open", fresh == true)
end

function M.brain(): any
	return ui.call("nemo.brain")
end

-- nil leaves the choice to Helm.
function M.set_brain(brain: Brain?): any
	return ui.call("nemo.set_brain", brain)
end

return M
