-- Same basename as shell_fixture.luau so the next mount shares its persist folder.
local base = "ds/look.luau::accent"
local accent = ui.persist(base, "default")
local own = ui.persist(base .. "_own", "#e0a83c")
local throughout = ui.persist(base .. "_throughout", true)

accent:set("orange")
own:set("#101040")
throughout:set(false)

return ui.column { w_full = true, h_full = true }
