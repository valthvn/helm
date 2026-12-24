-- A first project: a folder already there, or an empty one made in ~/Helm.

local ds = require("@ds")
local projects = require("@account/projects")
local sessions = require("@account/sessions")
local Onboarding = ds.Onboarding

export type Props = { on_back: () -> (), on_continue: () -> () }

local name = ui.state("onboarding_project_name", "")
local busy = ui.state("onboarding_project_busy", false)
local problem = ui.state("onboarding_project_problem", nil :: string?)
local taken = ui.state("onboarding_project_taken", false)

local function some(): boolean
	return #sessions.projects:get() > 0
end

local function failed(err: any)
	local why = if type(err) == "table" and err.message then tostring(err.message) else tostring(err)
	ui.batch(function()
		busy:set(false)
		if string.find(why, "Already exists", 1, true) then
			taken:set(true)
		else
			problem:set(why)
		end
	end)
end
local function begin(): boolean
	if busy:peek() then
		return false
	end
	ui.batch(function()
		busy:set(true)
		problem:set(nil)
		taken:set(false)
	end)
	return true
end
local function add(path: string, git: boolean)
	local here = sessions.now:peek().here
	if not here then
		failed(ui.t("shell.add_project.not_connected"):get())
		return
	end
	for _, p in sessions.projects:peek() do
		if p.device == here and p.path == path then
			busy:set(false)
			return
		end
	end
	projects.create(here, path, git):after(function()
		busy:set(false)
	end, failed)
end

local function choose()
	if begin() then
		projects.pick_folder(ui.t("onboarding.project.folder.dialog"):get()):after(function(chosen: any)
			if type(chosen) == "table" and type(chosen.path) == "string" then
				add(chosen.path, chosen.git == true)
			else
				busy:set(false)
			end
		end, failed)
	end
end
local function make()
	local asked = string.match(name:peek(), "^%s*(.-)%s*$") or ""
	if asked ~= "" and begin() then
		projects.fresh(asked):after(function(made: any)
			name:set("")
			add(made.path, true)
		end, failed)
	end
end

return function(props: Props): Node
	ui.effect(function()
		name:get()
		taken:set(false)
	end)
	return Onboarding.ScrollStep {
		place = "project",
		back = Onboarding.Back { on_click = props.on_back },
		aside = ui.show(function(): boolean
			return not some()
		end, Onboarding.Quiet { label = ui.t("onboarding.skip_for_now") :: any, on_click = props.on_continue }),
		continue = {
			label = ui.t("onboarding.project.finish") :: any,
			disabled = function(): boolean
				return not some() or busy:get()
			end,
			on_click = props.on_continue,
		},
		form = {
			measure = Onboarding.LIST_MEASURE,
			title = ui.t("onboarding.project.title") :: any,
			body = ui.t("onboarding.project.body") :: any,
		},
		ds.Settings.Group {
			ds.Settings.Row {
				label = ui.t("onboarding.project.folder.label"),
				description = ui.t("onboarding.project.folder.description"),
				lead = ds.ProviderCard.disc(ds.Icon { name = "folder", size = 16 }),
				control = ds.Button { ui.t("onboarding.project.folder.choose"), tone = "secondary", size = "sm", disabled = busy, on_click = choose },
			},
			ds.Settings.Row {
				label = ui.t("onboarding.project.fresh.label"),
				description = ui.t("onboarding.project.fresh.description"),
				lead = ds.ProviderCard.disc(ds.Icon { name = "plus", size = 16 }),
				control = ui.row {
					gap = "$space.2",
					items = "start",
					ui.div {
						w = 180,
						ds.TextField {
							value = name,
							name = ui.t("onboarding.project.fresh.name"),
							placeholder = ui.t("onboarding.project.fresh.name"),
							size = "sm",
							w_full = true,
							error = function(): string?
								return if taken:get() then ui.t("onboarding.project.fresh.taken"):get() else nil
							end :: any,
							on_commit = make,
						},
					},
					ds.Button {
						ui.t("onboarding.project.fresh.make"),
						tone = "secondary",
						size = "sm",
						disabled = function(): boolean
							return busy:get() or string.match(name:get(), "%S") == nil
						end,
						on_click = make,
					},
				},
			},
		},
		ui.show(function(): boolean
			return problem:get() ~= nil
		end, ds.Callout {
			tone = "danger",
			title = ui.t("shell.add_project.couldnt_add") :: any,
			body = function(): string
				return problem:get() or ""
			end,
		}),
		ui.show(some, ds.Settings.Group {
			ds.Settings.Each(sessions.projects, function(_p: sessions.Project, _i: number, row: any): Node
				return ds.Settings.Row {
					lead = ds.ProviderCard.disc(ds.Icon { name = "check", size = 16 }),
					label = function(): string
						return row:get().name
					end,
					description = function(): string
						return row:get().path
					end,
				}
			end, {
				key = function(p: any): string
					return p.id
				end,
			}),
		}),
	}
end
