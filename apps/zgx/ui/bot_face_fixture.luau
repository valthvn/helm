ui.theme.strict("warn")
local ds = require("@ds")
ds.setup()
local face = require("@ds/bot_face")

local SIZES = { 22, 34, 52, 112 }
local nodes: { Node } = {}
for i, key in face.KEYS do
	local size = SIZES[(i - 1) % #SIZES + 1]
	table.insert(
		nodes,
		ds.BotFace {
			id = `bot-face-{key}`,
			face = key,
			size = size,
			working = key == "relecture",
			label = key,
		}
	)
end
table.insert(nodes, ds.BotFace { id = "bot-face-unknown", face = "mystery-key", size = 34, label = "mystery-key" })
table.insert(nodes, ds.BotFace { id = "bot-face-unknown-again", face = "mystery-key", size = 34, label = "mystery-key" })

local parts = ui.state("fixture_bot_face_parts", {} :: any)
ui.command {
	id = "fixture.bot_face_parts",
	title = "Fixture: Bot face parts",
	run = function()
		local all = {}
		for _, key in face.KEYS do
			local shape, eyes, mouth = face.parts(key)
			all[key] = `{shape}:{eyes}:{mouth}`
		end
		local shape, eyes, mouth = face.parts("mystery-key")
		all.unknown = `{shape}:{eyes}:{mouth}`
		parts:set(all)
	end,
}

return ui.row { id = "bot-faces", gap = "$space.3", table.unpack(nodes) }
