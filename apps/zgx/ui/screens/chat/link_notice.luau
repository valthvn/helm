-- What the composer says when the chat's computer can't be reached and a message is on its way there.

local M = {}

local function say(key: string, english: string, args: { [string]: any }?): string
	if (ui :: any) == nil then
		return english
	end
	return ui.t(`chat.link_notice.{key}`, args):get()
end

export type Link = {
	host_unreachable: boolean?,
	host: string?,
	intent: boolean?,
}

export type Notice = { text: string }

function M.of(link: Link): Notice?
	if link.host_unreachable and link.intent then
		local host = link.host or say("the_host", "the host")
		return { text = say("unreachable", `Can't reach {host} — messages will send when it's reachable.`, { host = host }) }
	end
	return nil
end

return M
