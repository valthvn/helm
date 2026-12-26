//! Bots, Routines and the memory tools a Bot calls for itself.

use super::*;
use zeron_proto::bots::When;
use zeron_proto::{HarnessId, ReasoningLevel};

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateBotParams {
    name: String,
    face: String,
    mission: String,
    #[serde(default)]
    project_id: Option<String>,
    harness: HarnessId,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    reasoning: Option<ReasoningLevel>,
    #[serde(default)]
    routines: Vec<NewRoutineParams>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewRoutineParams {
    instruction: String,
    when: When,
    #[serde(default = "enabled")]
    enabled: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeBotParams {
    bot_id: String,
    name: String,
    face: String,
    mission: String,
    #[serde(default)]
    project_id: Option<String>,
    harness: HarnessId,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    reasoning: Option<ReasoningLevel>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetBotPausedParams {
    bot_id: String,
    paused: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BotParams {
    bot_id: String,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ListRoutinesParams {
    bot_id: Option<String>,
}

fn enabled() -> bool {
    true
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddRoutineParams {
    bot_id: String,
    instruction: String,
    when: When,
    #[serde(default = "enabled")]
    enabled: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangeRoutineParams {
    routine_id: String,
    #[serde(default)]
    instruction: Option<String>,
    #[serde(default)]
    when: Option<When>,
    #[serde(default)]
    enabled: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetRoutineEnabledParams {
    routine_id: String,
    enabled: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RoutineParams {
    routine_id: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BotTextParams {
    text: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BotReadPageParams {
    url: String,
    #[serde(default)]
    offset: usize,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BotMemoryParams {
    bot_id: String,
    #[serde(default)]
    forget: Option<String>,
}

fn failed(error: impl std::fmt::Display) -> RpcError {
    RpcError::Failed(error.to_string())
}

fn from_params(p: CreateBotParams) -> crate::bots::NewBot {
    crate::bots::NewBot {
        name: p.name,
        face: p.face,
        mission: p.mission,
        project_id: p.project_id,
        harness: p.harness,
        model: p.model,
        reasoning: p.reasoning,
    }
}

impl EngineRpc {
    fn bots(&self) -> Result<&crate::bots::Bots, RpcError> {
        self.bots
            .as_ref()
            .ok_or_else(|| failed("Bots are unavailable"))
    }

    fn bot_chat(&self) -> Result<String, RpcError> {
        let zeron_rpc::Caller::Agent { chat: Some(chat) } = zeron_rpc::caller() else {
            return Err(failed(
                "A Bot's tools are available only while that Bot is running",
            ));
        };
        if self.bots()?.bot_for_chat(&chat).is_none() {
            return Err(failed("This conversation isn't a Bot's conversation"));
        }
        Ok(chat)
    }

    pub(super) async fn bot_rpc(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<RpcReply, RpcError> {
        let bots = self.bots()?;
        match method {
            methods::LIST_BOTS => RpcReply::value(&bots.list_bots()),
            methods::WATCH_BOTS => Ok(RpcReply::Stream(watch_stream(bots.watch()))),
            methods::CREATE_BOT => {
                let mut p: CreateBotParams = parse_params(params)?;
                let routines = p
                    .routines
                    .drain(..)
                    .map(|routine| crate::bots::NewRoutine {
                        instruction: routine.instruction,
                        when: routine.when,
                        enabled: routine.enabled,
                    })
                    .collect();
                RpcReply::value(
                    &bots
                        .create_bot_with_routines(from_params(p), routines, chrono::Utc::now())
                        .map(|(bot, _)| bot)
                        .map_err(failed)?,
                )
            }
            methods::CHANGE_BOT => {
                let p: ChangeBotParams = parse_params(params)?;
                let next = crate::bots::NewBot {
                    name: p.name,
                    face: p.face,
                    mission: p.mission,
                    project_id: p.project_id,
                    harness: p.harness,
                    model: p.model,
                    reasoning: p.reasoning,
                };
                RpcReply::value(&bots.change_bot(&p.bot_id, next).map_err(failed)?)
            }
            methods::SET_BOT_PAUSED => {
                let p: SetBotPausedParams = parse_params(params)?;
                RpcReply::value(
                    &bots
                        .set_bot_paused(&p.bot_id, p.paused, chrono::Utc::now())
                        .map_err(failed)?,
                )
            }
            methods::DELETE_BOT => {
                let p: BotParams = parse_params(params)?;
                bots.delete_bot(&p.bot_id).await.map_err(failed)?;
                RpcReply::value(&serde_json::json!({ "ok": true }))
            }
            methods::LIST_ROUTINES => {
                let p: ListRoutinesParams = parse_params(params)?;
                RpcReply::value(&bots.list_routines(p.bot_id.as_deref()))
            }
            methods::ADD_ROUTINE => {
                let p: AddRoutineParams = parse_params(params)?;
                RpcReply::value(
                    &bots
                        .add_routine(
                            &p.bot_id,
                            p.instruction,
                            p.when,
                            p.enabled,
                            chrono::Utc::now(),
                        )
                        .map_err(failed)?,
                )
            }
            methods::CHANGE_ROUTINE => {
                let p: ChangeRoutineParams = parse_params(params)?;
                RpcReply::value(
                    &bots
                        .edit_routine(
                            &p.routine_id,
                            p.instruction,
                            p.when,
                            p.enabled,
                            chrono::Utc::now(),
                        )
                        .map_err(failed)?,
                )
            }
            methods::SET_ROUTINE_ENABLED => {
                let p: SetRoutineEnabledParams = parse_params(params)?;
                RpcReply::value(
                    &bots
                        .set_routine_enabled(&p.routine_id, p.enabled, chrono::Utc::now())
                        .map_err(failed)?,
                )
            }
            methods::DELETE_ROUTINE => {
                let p: RoutineParams = parse_params(params)?;
                bots.delete_routine(&p.routine_id).map_err(failed)?;
                RpcReply::value(&serde_json::json!({ "ok": true }))
            }
            methods::RUN_ROUTINE_NOW => {
                let p: RoutineParams = parse_params(params)?;
                RpcReply::value(
                    &bots
                        .run_routine_now(&p.routine_id, chrono::Utc::now())
                        .map_err(failed)?,
                )
            }
            methods::BOT_REMEMBER => {
                let p: BotTextParams = parse_params(params)?;
                let chat = self.bot_chat()?;
                let changed = bots.remember_for_chat(&chat, &p.text).map_err(failed)?;
                RpcReply::value(&serde_json::json!({ "changed": changed }))
            }
            methods::BOT_FORGET => {
                let p: BotTextParams = parse_params(params)?;
                let chat = self.bot_chat()?;
                bots.forget_for_chat(&chat, &p.text).map_err(failed)?;
                RpcReply::value(&serde_json::json!({ "changed": true }))
            }
            methods::BOT_READ_PAGE => {
                let p: BotReadPageParams = parse_params(params)?;
                self.bot_chat()?;
                let text = crate::read_page::read_page(&p.url, p.offset)
                    .await
                    .map_err(failed)?;
                RpcReply::value(&text)
            }
            methods::BOT_MEMORY => {
                let p: BotMemoryParams = parse_params(params)?;
                let bot = bots.bot(&p.bot_id).ok_or_else(|| failed("no such Bot"))?;
                let memory = self
                    .memory
                    .as_ref()
                    .ok_or_else(|| failed("Bots' memory is unavailable"))?;
                if let Some(text) = p.forget.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
                    let about = crate::memory::About::bot(&bot.id, &bot.name);
                    memory.forget(&about, text, true).map_err(failed)?;
                }
                RpcReply::value(&serde_json::json!({
                    "lines": memory.bot_lines(&bot.id).map_err(failed)?,
                }))
            }
            _ => Err(RpcError::UnknownMethod(method.to_owned())),
        }
    }
}
