local M = {}

export type State = "signed_out" | "signed_in"
export type User = { id: string, email: string, first_name: string? }
export type Account = { state: State, user: User? }

M.account = ui.shared("account", { state = "signed_out" } :: Account)

M.state = ui.computed(function(): State
	return (M.account:get() :: Account).state
end)
M.user = ui.computed(function(): User?
	return (M.account:get() :: Account).user
end)
M.signed_in = ui.computed(function(): boolean
	return M.state:get() == "signed_in"
end)

return M
