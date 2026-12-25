//! A Bot's private memory tools. The engine chooses the memory from the authenticated chat.

use serde::Deserialize;
use serde_json::{Value, json};
use zeron_rpc::methods;

use super::{ToolDef, Tools, parse};

pub(super) const REMEMBER: &str = "remember";
pub(super) const FORGET: &str = "forget";

pub(super) fn catalog() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: REMEMBER,
            description: "Add one short sentence to your own memory. It lasts across your Routines. Passwords, keys and other secrets are refused.",
            input_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        },
        ToolDef {
            name: FORGET,
            description: "Remove one line from your own memory, given word for word. What the person wrote or changed can only be removed when they ask.",
            input_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryArgs {
    text: String,
}

impl Tools {
    pub(super) fn is_bot(&self) -> bool {
        self.zeron
            .origin()
            .chat_id
            .as_deref()
            .is_some_and(zeron_proto::bots::is_bot_chat)
    }

    pub(super) async fn bot_call(&self, name: &str, args: Value) -> Result<Value, String> {
        let args: MemoryArgs = parse(args)?;
        let result = match name {
            REMEMBER => {
                self.zeron
                    .call(methods::BOT_REMEMBER, json!({ "text": args.text }))
                    .await
            }
            FORGET => {
                self.zeron
                    .call(methods::BOT_FORGET, json!({ "text": args.text }))
                    .await
            }
            other => return Err(format!("unknown Bot memory tool: {other}")),
        };
        result.map_err(|error| format!("{error:#}"))
    }
}
