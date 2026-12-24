use serde::Deserialize;
use serde_json::{Value, json};
use zeron_rpc::{RpcError, methods};

use super::{ToolDef, Tools};

pub(super) const RUN_COMMAND: &str = "run_command";
pub(super) const COMMAND_OUTPUT: &str = "command_output";
pub(super) const STOP_COMMAND: &str = "stop_command";
pub(super) const LIST_COMMANDS: &str = "list_commands";
pub(super) const NAMES: [&str; 4] = [RUN_COMMAND, COMMAND_OUTPUT, STOP_COMMAND, LIST_COMMANDS];

const DEFAULT_TIMEOUT_SECS: u64 = 120;
const MAX_TIMEOUT_SECS: u64 = 600;

#[derive(Default)]
pub(super) struct CommandState {
    cwd: tokio::sync::Mutex<Option<String>>,
}

fn id_schema() -> Value {
    json!({ "type": "string", "description": "The command's id, from run_command with background." })
}

pub(super) fn catalog() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: RUN_COMMAND,
            description: "Run a shell command, exactly as you would with your own shell tool: builds, tests, git, package managers, scripts, servers. It runs in the user's shell (PowerShell on Windows) with the PATH and variables their login shell sets, and no input or terminal. The working directory carries over between commands (`cd` sticks; environment variables don't); the first one starts in `cwd`, or your chat's folder, or home. Returns `output` (stdout and stderr together; long output keeps its start and end), `exitCode`, and `timedOut`: a command still running at `timeout_secs` (default 120, at most 600) is killed with everything it started, and anything a command leaves running (`server &`) ends with it. For something that keeps running — a dev server, a watcher, a long build — pass `background: true`: it returns an `id` at once; read what it prints with command_output and stop it with stop_command. Background commands stop on their own when this chat is archived or deleted. Only a chat with full access may use this.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "The command, as you'd type it in a terminal." },
                    "cwd": { "type": "string", "description": "Folder to run it in (sets where later commands start, too)." },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_SECS, "default": DEFAULT_TIMEOUT_SECS },
                    "background": { "type": "boolean", "default": false, "description": "Leave it running and return its id at once." }
                },
                "required": ["command"]
            }),
        },
        ToolDef {
            name: COMMAND_OUTPUT,
            description: "What a background command printed since you last asked (its newest 48 KiB; `omittedBytes` counts what's gone), and whether it's `running`, `exited` (with `exitCode`) or `stopped`. To wait for something (a server to be ready), run_command `sleep 2` and ask again.",
            input_schema: json!({ "type": "object", "properties": { "id": id_schema() }, "required": ["id"] }),
        },
        ToolDef {
            name: STOP_COMMAND,
            description: "Stop a background command and everything it started; returns what it printed since you last asked.",
            input_schema: json!({ "type": "object", "properties": { "id": id_schema() }, "required": ["id"] }),
        },
        ToolDef {
            name: LIST_COMMANDS,
            description: "The background commands this chat started: each one's id, command, folder, status and how long it ran. Ended ones are listed for an hour.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
    ]
}

#[derive(Deserialize)]
pub(super) struct RunArgs {
    command: String,
    cwd: Option<String>,
    timeout_secs: Option<u64>,
    #[serde(default)]
    background: bool,
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, String> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).map_err(|e| format!("invalid arguments: {e}"))
}

fn said(error: RpcError) -> anyhow::Error {
    match error {
        RpcError::Failed(message) => anyhow::anyhow!(message),
        other => anyhow::anyhow!("{other}"),
    }
}

impl Tools {
    pub(super) async fn commands(&self, tool: &str, args: Value) -> Result<Value, String> {
        let result = match tool {
            RUN_COMMAND => self.run_command(parse(args)?).await,
            COMMAND_OUTPUT => {
                self.command_call(methods::READ_COMMAND_OUTPUT, parse(args)?)
                    .await
            }
            STOP_COMMAND => self.command_call(methods::STOP_COMMAND, parse(args)?).await,
            _ => self.list_commands().await,
        };
        result.map_err(|e| format!("{e:#}"))
    }

    async fn run_command(&self, args: RunArgs) -> anyhow::Result<Value> {
        anyhow::ensure!(!args.command.trim().is_empty(), "command is empty");
        let asked = args
            .cwd
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_owned);
        let remembered = match &asked {
            Some(_) => None,
            None => self.command_state.cwd.lock().await.clone(),
        };
        let timeout = args
            .timeout_secs
            .unwrap_or(DEFAULT_TIMEOUT_SECS)
            .clamp(1, MAX_TIMEOUT_SECS);
        let mut params = json!({ "command": args.command, "timeoutMs": timeout * 1000 });
        if args.background {
            params["background"] = json!(true);
        }
        if let Some(chat) = &self.zeron.origin().chat_id {
            params["chatId"] = json!(chat);
        }
        let send = |cwd: Option<&String>| {
            let mut params = params.clone();
            if let Some(cwd) = cwd {
                params["cwd"] = json!(cwd);
            }
            self.zeron.call_rpc(methods::RUN_COMMAND, params)
        };
        let reply = match send(asked.as_ref().or(remembered.as_ref())).await {
            Err(RpcError::Failed(message))
                if remembered.is_some() && message.starts_with("No folder") =>
            {
                *self.command_state.cwd.lock().await = None;
                send(None).await
            }
            other => other,
        };
        let outcome = reply.map_err(said)?;
        if !args.background
            && let Some(cwd) = outcome["cwd"].as_str().map(str::to_owned).or(asked)
        {
            *self.command_state.cwd.lock().await = Some(cwd);
        }
        Ok(outcome)
    }

    async fn command_call(&self, method: &str, args: IdArgs) -> anyhow::Result<Value> {
        self.zeron.call_rpc(method, json!({ "id": args.id })).await.map_err(said)
    }

    async fn list_commands(&self) -> anyhow::Result<Value> {
        let mut params = json!({});
        if let Some(chat) = &self.zeron.origin().chat_id {
            params["chatId"] = json!(chat);
        }
        let listed = self
            .zeron
            .call_rpc(methods::LIST_BACKGROUND_COMMANDS, params)
            .await
            .map_err(said)?;
        Ok(json!({ "commands": listed }))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::zeron::{Origin, Zeron};

    struct Engine {
        calls: std::sync::Mutex<Vec<(String, Value)>>,
    }

    #[async_trait::async_trait]
    impl zeron_rpc::RpcService for Engine {
        async fn handle(
            &self,
            method: &str,
            params: Value,
        ) -> Result<zeron_rpc::RpcReply, RpcError> {
            use zeron_rpc::RpcReply;
            if method.contains("Command") {
                self.calls
                    .lock()
                    .unwrap()
                    .push((method.to_owned(), params.clone()));
            }
            Ok(match method {
                methods::RUN_COMMAND if params["background"] == true => {
                    RpcReply::Value(json!({ "id": "cmd-1", "status": "running", "command": params["command"] }))
                }
                methods::RUN_COMMAND => {
                    if params["cwd"] == "/gone" {
                        return Err(RpcError::Failed("No folder /gone".into()));
                    }
                    let cwd = params["command"]
                        .as_str()
                        .and_then(|c| c.strip_prefix("cd "))
                        .map(str::to_owned)
                        .or_else(|| params["cwd"].as_str().map(str::to_owned))
                        .unwrap_or_else(|| "/home/me".into());
                    RpcReply::Value(json!({ "exitCode": 0, "output": "hi\n", "timedOut": false, "durationMs": 5, "cwd": cwd }))
                }
                methods::READ_COMMAND_OUTPUT | methods::STOP_COMMAND => {
                    RpcReply::Value(json!({ "id": params["id"], "status": "running", "output": "listening\n" }))
                }
                methods::LIST_BACKGROUND_COMMANDS => RpcReply::Value(json!([{ "id": "cmd-1", "status": "running" }])),
                other => return Err(RpcError::UnknownMethod(other.into())),
            })
        }
    }

    fn tools(engine: Arc<Engine>) -> Tools {
        let origin = Origin {
            chat_id: Some("chat-1".into()),
            ..Default::default()
        };
        Tools::new(Arc::new(Zeron::with_client(
            zeron_rpc::memory_client(engine),
            origin,
        )))
    }

    fn last(engine: &Engine) -> (String, Value) {
        engine.calls.lock().unwrap().last().cloned().unwrap()
    }

    #[tokio::test]
    async fn cd_carries_over_to_the_next_command() {
        let engine = Arc::new(Engine {
            calls: Default::default(),
        });
        let tools = tools(engine.clone());
        let ran = tools
            .call(RUN_COMMAND, json!({ "command": "echo hi", "cwd": "/srv", "timeout_secs": 5 }))
            .await
            .unwrap();
        assert_eq!(
            (ran["output"].as_str(), ran["exitCode"].as_i64()),
            (Some("hi\n"), Some(0))
        );
        assert_eq!(
            last(&engine).1,
            json!({ "command": "echo hi", "cwd": "/srv", "timeoutMs": 5000, "chatId": "chat-1" })
        );
        tools
            .call(
                RUN_COMMAND,
                json!({ "command": "cd /srv/app" }),
            )
            .await
            .unwrap();
        tools
            .call(RUN_COMMAND, json!({ "command": "ls" }))
            .await
            .unwrap();
        assert_eq!(last(&engine).1["cwd"], "/srv/app");
        tools
            .call(
                RUN_COMMAND,
                json!({ "command": "ls", "timeout_secs": 100000 }),
            )
            .await
            .unwrap();
        let (_, here) = last(&engine);
        assert_eq!(here["timeoutMs"], MAX_TIMEOUT_SECS * 1000);
        tools
            .call(RUN_COMMAND, json!({ "command": "cd /gone" }))
            .await
            .unwrap();
        tools
            .call(RUN_COMMAND, json!({ "command": "ls" }))
            .await
            .unwrap();
        assert!(last(&engine).1.get("cwd").is_none());

        assert!(
            tools
                .call(RUN_COMMAND, json!({ "command": " " }))
                .await
                .unwrap_err()
                .contains("empty")
        );
    }

    #[tokio::test]
    async fn a_background_command_is_found_again_by_its_id() {
        let engine = Arc::new(Engine {
            calls: Default::default(),
        });
        let tools = tools(engine.clone());
        let started = tools
            .call(
                RUN_COMMAND,
                json!({ "command": "npm run dev", "background": true }),
            )
            .await
            .unwrap();
        assert_eq!(started["id"], "cmd-1");
        assert_eq!(last(&engine).1["background"], true);

        let read = tools
            .call(COMMAND_OUTPUT, json!({ "id": "cmd-1" }))
            .await
            .unwrap();
        assert_eq!(read["output"], "listening\n");
        assert_eq!(read["id"], "cmd-1");
        assert_eq!(
            last(&engine),
            (
                methods::READ_COMMAND_OUTPUT.to_owned(),
                json!({ "id": "cmd-1" })
            )
        );

        tools
            .call(STOP_COMMAND, json!({ "id": "cmd-1" }))
            .await
            .unwrap();
        assert_eq!(last(&engine).0, methods::STOP_COMMAND);

        let listed = tools
            .call(LIST_COMMANDS, json!({}))
            .await
            .unwrap();
        assert_eq!(listed["commands"][0]["id"], "cmd-1");
        assert_eq!(
            last(&engine).1,
            json!({ "chatId": "chat-1" })
        );
    }

}
