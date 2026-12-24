-- Zeron's own `/` commands, beside the agent's (crates/ui/src/composer.rs `WorkspaceCommand`, run by shell.rs): each does something in the window rather than goin

local locale = require("@ds/locale")

local M = {}

export type Command = { name: string, detail: string, chat: boolean }

M.CATALOG = {
	{ name = "model", detail = "Helm: choose agent, model and effort; add a few letters to search", chat = false },
	{ name = "new", detail = "Helm: start a new conversation", chat = false },
	{ name = "resume", detail = "Helm: search and open conversations", chat = false },
	{ name = "settings", detail = "Helm: open settings", chat = false },
	{ name = "files", detail = "Helm: open project files", chat = true },
	{ name = "terminal", detail = "Helm: open a terminal", chat = true },
	{ name = "rename", detail = "Helm: rename this conversation", chat = true },
	{ name = "stop", detail = "Helm: stop the active run", chat = true },
} :: { Command }

function M.rows(taken: { [string]: boolean }, in_chat: boolean): { any }
	local out = {}
	for _, c in M.CATALOG do
		if c.chat and not in_chat then
			continue
		end
		local name = c.name
		while taken[name] do
			name = `zeron:{name}`
		end
		table.insert(out, {
			value = name,
			label = `/{name}`,
			detail = locale.s(`chat.zeron_commands.{c.name}`),
			icon = "command",
			consume = true,
			zeron = c.name,
		})
	end
	return out
end

-- The command a draft is, and what follows it: only `/model` takes words, the ones its search opens on.
function M.of_text(text: string, rows: { any }): (string?, string?)
	local token, rest = string.match(text, "^/([%w%./_:%-]+)%s*(.-)%s*$")
	if not token then
		return nil, nil
	end
	for _, r in rows do
		if r.zeron and r.value == token and (rest == "" or (r.zeron == "model" and not string.find(rest, "\n", 1, true))) then
			return r.zeron, rest
		end
	end
	return nil, nil
end

function M.run(name: string, session: string?, rest: string?)
	local req: any = require
	if name == "model" then
		req("@app/screens/chat/shared").open_model_picker(rest)
	elseif name == "new" then
		req("@app/screens/shell/route").new_chat()
	elseif name == "resume" then
		req("@app/screens/shell/view").palette:set(true)
	elseif name == "settings" then
		req("@app/screens/shell/route").settings()
	elseif name == "files" then
		req("@app/screens/panel").show_files()
	elseif name == "terminal" then
		req("@app/screens/panel").show_terminal()
	elseif name == "rename" and session then
		req("@app/screens/shell/sidebar").rename(session)
	elseif name == "stop" and session then
		req("@app/screens/chat/store").interrupt(session)
	end
end

return M
