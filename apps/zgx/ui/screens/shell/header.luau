-- The page's own line at the top of the window: which project, then which task or page, over a line of dots. The tabs take its place once there are two (screens/shell/session_tabs).

local ds = require("@ds")
local locale = require("@ds/locale")
local route = require("@app/screens/shell/route")
local sessions = require("@account/sessions")

local M = {}

-- What stands before the bar, and after it.
local function words(): (string, string)
	local now = route.current:get()
	if now.name == "settings" then
		local settings: any = require("@app/screens/shell/settings")
		return locale.s("settings.shell.heading"), settings.heading_of(now.page or "general")
	end
	if now.name == "plugin" then
		for _, p in (ui.shared("plugins.pages", {} :: { any }):get() or {}) :: { any } do
			if p.plugin == now.plugin and p.id == now.page then
				return "", p.title or ""
			end
		end
		return "", locale.s("shell.page.plugin")
	end
	if route.is_nemo(now.session) then
		return "", "Nemo"
	end
	if now.name ~= "session" then
		return "", locale.s("ds.sidebar.new_chat")
	end
	local all = sessions.now:get()
	for _, list in { all.chats, all.archived or {} } do
		for _, c in list do
			if c.id == now.session then
				for _, p in sessions.projects:get() do
					if p.id == c.project then
						return p.name, c.title
					end
				end
				return "", c.title
			end
		end
	end
	return "", ""
end

export type Props = { left: () -> number, right: () -> number, h: () -> number, shown: () -> boolean }

function M.Header(props: Props): Node
	local function place(): string
		return (words())
	end
	local function title(): string
		local _, t = words()
		return t
	end
	return ui.row {
		id = "session-header",
		absolute = true,
		left = props.left,
		right = props.right,
		top = 0,
		h = props.h,
		gap = "$space.3",
		items = "center",
		pointer_events = "none",
		hidden = function(): boolean
			return not props.shown()
		end,
		ui.show(function(): boolean
			return place() ~= ""
		end, ui.row {
			shrink = 0,
			max_w = "50%",
			gap = "$space.3",
			items = "center",
			ds.FadeText { place, id = "page-project", font = "$font.mono", text_size = "$font.size.sm", color = "$text.secondary" },
			ui.text { "/", literal = true, shrink = 0, text_size = "$zeron.list.text", color = "$text.tertiary", aria_hidden = true },
		}),
		ds.FadeText { title, id = "page-title", grow = 1, min_w = 0, text_size = "$zeron.list.text", weight = "$font.weight.semibold", color = "$text.primary" },
	}
end

return M
