local M = {}

export type Language = { value: string, label: Message }

M.LANGUAGES = {
	{ value = "system", label = ui.t("language.system") },
	{ value = "en", label = ui.t("language.en") },
	{ value = "fr", label = ui.t("language.fr") },
	{ value = "zh-Hans", label = ui.t("language.zh_hans") },
} :: { Language }

M.chosen = ui.persist("settings_language", "system")

local shown = ui.shared("zeron.locale", "en")

ui.effect(function()
	local v = M.chosen:get()
	ui.locale:set(if v == "system" then nil else v)
	if v ~= "system" then
		shown:set(v)
		return
	end
	ui.after(0, function()
		if M.chosen:peek() == "system" then
			shown:set(ui.locale.current)
		end
	end)
end)

ui.effect(function()
	local words = {
		one = ui.t("engine.quit.working", { n = 1 }):get(),
		other = ui.t("engine.quit.working", { n = 999999 }):get(),
		detail = ui.t("engine.quit.detail"):get(),
		keep = ui.t("engine.quit.keep"):get(),
		stop = ui.t("engine.quit.stop"):get(),
	}
	pcall(ui.invoke, "app.quit_words", words)
end)

-- What the engine says while no window is open: it has no catalog of its own.
ui.effect(function()
	-- The engine fills `{name}` itself when a Bot notification is posted.
	local raw = { name = "{name}" }
	local words = { updates_title = ui.t("settings.notifications.agent_updates.label"):get() }
	for _, kind in {
		"done",
		"input",
		"failed",
		"limited",
		"asks",
		"untitled",
		"updates",
		"bot_found_title",
		"bot_failed_title",
		"bot_waiting_title",
	} do
		words[kind] = ui.t(`settings.notifications.news.{kind}`, raw):get()
	end
	pcall(ui.invoke, "app.news_words", words)
end)

function M.options(): { { value: string, label: string } }
	local out = {}
	for _, l in M.LANGUAGES do
		table.insert(out, { value = l.value, label = l.label:get() })
	end
	return out
end

return M
