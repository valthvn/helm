//! A Bot's closed catalogue: reading Helm and public web pages, plus its own memory.

use serde::Deserialize;
use serde_json::{Value, json};
use zeron_rpc::methods;

use super::{ChatArgs, ListChatsArgs, ReadChatArgs, ToolDef, Tools, chat_key_schema, parse};

pub(super) const REMEMBER: &str = "remember";
pub(super) const FORGET: &str = "forget";
pub(super) const LIST_PROJECTS: &str = "list_projects";
pub(super) const LIST_CHATS: &str = "list_chats";
pub(super) const GET_CHAT: &str = "get_chat";
pub(super) const READ_CHAT: &str = "read_chat";
pub(super) const READ_PAGE: &str = "read_page";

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
        ToolDef {
            name: LIST_PROJECTS,
            description: "Projects: the folders Helm works in. Use ids when names or paths repeat.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        ToolDef {
            name: LIST_CHATS,
            description: "Chats with project, harness/model, sidebar status, and last activity. Status is working, waiting (its turn ended into waiting on work that wakes it: waitingOn says what), awaitingInput (needs input), completed (unseen result), errored, or idle. statusStale marks expired live reports; terminalActivity explains OSC 7501 reports. sessionStatus is native execution state. Newest activity first.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Only chats in this project (id, path, or name)." },
                    "include_archived": { "type": "boolean", "default": false },
                    "parent": { "type": "string", "description": "Only chats created by this chat (id, prefix, or title)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 50 }
                }
            }),
        },
        ToolDef {
            name: GET_CHAT,
            description: "One chat's metadata, live status, and any question its agent is currently blocked on.",
            input_schema: chat_key_schema(json!({})),
        },
        ToolDef {
            name: READ_CHAT,
            description: "Read a chat's transcript as plain messages (newest window by default). Tool calls are summarized one per line.",
            input_schema: chat_key_schema(json!({
                "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 40, "description": "How many messages, counted from the newest." },
                "offset": { "type": "integer", "minimum": 0, "default": 0, "description": "Skip this many newest messages (paging backwards)." },
                "include_reasoning": { "type": "boolean", "default": false },
                "include_tools": { "type": "boolean", "default": true }
            })),
        },
        ToolDef {
            name: READ_PAGE,
            description: "Read a public http or https web page as text: its title, final URL, and up to about 20,000 characters. Pass offset to read the next part. To search, open a search engine's plain HTML page such as https://html.duckduckgo.com/html/?q=... and then read the result links.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "The public http or https URL to read." },
                    "offset": { "type": "integer", "minimum": 0, "default": 0, "description": "Character offset of the part to return." }
                },
                "required": ["url"]
            }),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryArgs {
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadPageArgs {
    url: String,
    #[serde(default)]
    offset: usize,
}

impl Tools {
    pub(crate) fn is_bot(&self) -> bool {
        self.zeron
            .origin()
            .chat_id
            .as_deref()
            .is_some_and(zeron_proto::bots::is_bot_chat)
    }

    pub(super) async fn bot_call(&self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            REMEMBER => {
                let args: MemoryArgs = parse(args)?;
                self.zeron
                    .call(methods::BOT_REMEMBER, json!({ "text": args.text }))
                    .await
                    .map_err(|error| format!("{error:#}"))
            }
            FORGET => {
                let args: MemoryArgs = parse(args)?;
                self.zeron
                    .call(methods::BOT_FORGET, json!({ "text": args.text }))
                    .await
                    .map_err(|error| format!("{error:#}"))
            }
            LIST_PROJECTS => self
                .list_projects()
                .await
                .map_err(|error| format!("{error:#}")),
            LIST_CHATS => self
                .list_chats(parse::<ListChatsArgs>(args)?)
                .await
                .map_err(|error| format!("{error:#}")),
            GET_CHAT => self
                .get_chat(parse::<ChatArgs>(args)?)
                .await
                .map_err(|error| format!("{error:#}")),
            READ_CHAT => self
                .read_chat(parse::<ReadChatArgs>(args)?)
                .await
                .map_err(|error| format!("{error:#}")),
            READ_PAGE => {
                let args: ReadPageArgs = parse(args)?;
                self.zeron
                    .call(
                        methods::BOT_READ_PAGE,
                        json!({ "url": args.url, "offset": args.offset }),
                    )
                    .await
                    .map_err(|error| format!("{error:#}"))
            }
            other => return Err(format!("{other} isn't available to a Bot")),
        }
    }
}
