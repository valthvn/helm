//! Nemo's tools for Bots and their Routines.

use anyhow::{Context, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use zeron_proto::bots::{Bot as BotRecord, Routine, Weekday, When};
use zeron_proto::{HarnessId, ReasoningLevel, Session, SessionStatus, Space};
use zeron_rpc::methods;

use super::{ReadChatArgs, ToolDef, Tools, default_harness, parse, parse_enum};
use crate::zeron::session_for;

const LIST_BOTS: &str = "list_bots";
const CREATE_BOT: &str = "create_bot";
const READ_BOT: &str = "read_bot";
const CHANGE_BOT: &str = "change_bot";
const PAUSE_BOT: &str = "pause_bot";
const DELETE_BOT: &str = "delete_bot";
const MESSAGE_BOT: &str = "message_bot";
const RUN_ROUTINE: &str = "run_routine";
const ADD_ROUTINE: &str = "add_routine";
const CHANGE_ROUTINE: &str = "change_routine";
const REMOVE_ROUTINE: &str = "remove_routine";

const ASKED: &str = "Helm asks the person: this isn't done yet. Tell them in one sentence what waits for them, then end your turn: you're told what they decided.";
/// The faces the interface draws (apps/zgx/ui/ds/bot_face.luau).
const FACES: [&str; 8] = [
    "veille", "relecture", "courrier", "atelier", "guet", "chronique", "sentinelle", "messager",
];

/// A face for a Bot given none: always the same for a name, and varied between names.
fn face_for(name: &str) -> &'static str {
    let sum: usize = name.trim().to_lowercase().bytes().map(usize::from).sum();
    FACES[sum % FACES.len()]
}

pub(super) fn handles(name: &str) -> bool {
    matches!(
        name,
        LIST_BOTS
            | CREATE_BOT
            | READ_BOT
            | CHANGE_BOT
            | PAUSE_BOT
            | DELETE_BOT
            | MESSAGE_BOT
            | RUN_ROUTINE
            | ADD_ROUTINE
            | CHANGE_ROUTINE
            | REMOVE_ROUTINE
    )
}

fn bot_schema(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn routine_schema() -> Value {
    json!({
        "type": "string",
        "description": "The Routine's id, or its exact instruction."
    })
}

fn when_schema() -> Value {
    json!({
        "type": "object",
        "description": "When the Routine runs, in the computer's local time. Write either {\"every_minutes\": N} or {\"days\": [\"mon\", ...] | \"every day\" | \"weekdays\", \"at\": \"HH:MM\"}.",
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "every_minutes": {
                        "type": "integer",
                        "minimum": 5,
                        "description": "Minutes between runs, for example 30."
                    }
                },
                "required": ["every_minutes"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "days": {
                        "oneOf": [
                            {
                                "type": "array",
                                "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] },
                                "minItems": 1,
                                "uniqueItems": true
                            },
                            { "type": "string", "enum": ["every day", "weekdays"] }
                        ]
                    },
                    "at": {
                        "type": "string",
                        "description": "A 24-hour local time, for example \"08:00\"."
                    }
                },
                "required": ["days", "at"],
                "additionalProperties": false
            }
        ]
    })
}

pub(super) fn catalog() -> Vec<ToolDef> {
    let bot = bot_schema("The Bot's id, or its exact name without regard to case.");
    let routine = routine_schema();
    vec![
        ToolDef {
            name: LIST_BOTS,
            description: "Every Bot: name, mission, project, agent and model, whether it is paused or busy, and its Routines with their schedule in plain words, next run and last outcome.",
            input_schema: json!({ "type": "object", "properties": {} }),
        },
        ToolDef {
            name: CREATE_BOT,
            description: "Create a lasting Bot for one mission, with any Routines it should run. Use this when the person wants something done regularly. The Bot and its Routines are created together, or not at all. Say when its next Routine will run.",
            input_schema: json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "A short name the person will recognise." },
                "mission": { "type": "string", "description": "The Bot's lasting purpose, in a sentence or two." },
                "project": { "type": "string", "description": "The project whose files it reads (id or name). Omit for a Bot that works outside projects." },
                "agent": { "type": "string", "description": "An agent's id (list_agents). Omit to use the same default as start_task." },
                "model": { "type": "string", "description": "A model id offered by the agent. Omit to use the same default as start_task." },
                "effort": { "type": "string", "description": "Reasoning effort, only when the person asked for one." },
                "face": { "type": "string", "enum": FACES, "description": "Its face; Helm picks one if omitted." },
                "routines": { "type": "array", "description": "Routines created with the Bot.", "items": {
                    "type": "object",
                    "properties": {
                        "instruction": { "type": "string", "description": "What the Bot should do each time." },
                        "when": when_schema()
                    },
                    "required": ["instruction", "when"],
                    "additionalProperties": false
                } }
            }, "required": ["name", "mission"] }),
        },
        ToolDef {
            name: READ_BOT,
            description: "The latest messages in a Bot's conversation, short like read_task.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "limit": { "type": "integer", "default": 6 }
            }, "required": ["bot"] }),
        },
        ToolDef {
            name: CHANGE_BOT,
            description: "Change only the Bot fields you pass. A Bot's conversation and Routines stay.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "name": { "type": "string" },
                "mission": { "type": "string" },
                "project": { "type": "string", "description": "The new project's id or name." },
                "agent": { "type": "string", "description": "A different agent's id (list_agents)." },
                "model": { "type": "string", "description": "A model id offered by the chosen agent." },
                "effort": { "type": "string", "description": "Reasoning effort for the chosen model." },
                "face": { "type": "string", "enum": FACES, "description": "A new face." }
            }, "required": ["bot"] }),
        },
        ToolDef {
            name: PAUSE_BOT,
            description: "Pause or resume a Bot. While paused, its Routines do not run.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "paused": { "type": "boolean" }
            }, "required": ["bot", "paused"] }),
        },
        ToolDef {
            name: DELETE_BOT,
            description: "Delete a Bot, its Routines and its conversation for good. Helm asks the person first.",
            input_schema: json!({ "type": "object", "properties": { "bot": bot }, "required": ["bot"] }),
        },
        ToolDef {
            name: MESSAGE_BOT,
            description: "Pass on what the person wants said to a Bot. It arrives through Nemo; if the Bot is busy, Helm queues it for when the Bot is free.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "text": { "type": "string" }
            }, "required": ["bot", "text"] }),
        },
        ToolDef {
            name: RUN_ROUTINE,
            description: "Run one of a Bot's Routines now, in the Bot's conversation.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "routine": routine
            }, "required": ["bot", "routine"] }),
        },
        ToolDef {
            name: ADD_ROUTINE,
            description: "Add a Routine to a Bot. A Routine more often than every 30 minutes uses quota, so Helm asks the person first.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "instruction": { "type": "string", "description": "What the Bot should do each time." },
                "when": when_schema()
            }, "required": ["bot", "instruction", "when"] }),
        },
        ToolDef {
            name: CHANGE_ROUTINE,
            description: "Change only the Routine fields you pass: its instruction, schedule, or whether it is enabled. A schedule more often than every 30 minutes waits for the person.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "routine": routine,
                "instruction": { "type": "string" },
                "when": when_schema(),
                "enabled": { "type": "boolean" }
            }, "required": ["bot", "routine"] }),
        },
        ToolDef {
            name: REMOVE_ROUTINE,
            description: "Remove a Routine from a Bot. The Bot and its other Routines stay.",
            input_schema: json!({ "type": "object", "properties": {
                "bot": bot,
                "routine": routine
            }, "required": ["bot", "routine"] }),
        },
    ]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WhenArgs {
    every_minutes: Option<u32>,
    days: Option<DaysArgs>,
    at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum DaysArgs {
    Explicit(Vec<String>),
    Named(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateRoutineArgs {
    instruction: String,
    when: WhenArgs,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateBotArgs {
    name: String,
    mission: String,
    project: Option<String>,
    agent: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    face: Option<String>,
    #[serde(default)]
    routines: Vec<CreateRoutineArgs>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadBotArgs {
    bot: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeBotArgs {
    bot: String,
    name: Option<String>,
    mission: Option<String>,
    project: Option<String>,
    agent: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    face: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PauseBotArgs {
    bot: String,
    paused: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BotArgs {
    bot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageBotArgs {
    bot: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoutineArgs {
    bot: String,
    routine: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddRoutineArgs {
    bot: String,
    instruction: String,
    when: WhenArgs,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeRoutineArgs {
    bot: String,
    routine: String,
    instruction: Option<String>,
    when: Option<WhenArgs>,
    enabled: Option<bool>,
}

fn parse_args<T: serde::de::DeserializeOwned>(args: Value) -> anyhow::Result<T> {
    parse(args).map_err(anyhow::Error::msg)
}

pub(super) async fn call(tools: &Tools, name: &str, args: Value) -> anyhow::Result<Value> {
    let args = if args.is_null() { json!({}) } else { args };
    match name {
        LIST_BOTS => list(tools).await,
        CREATE_BOT => create(tools, parse_args(args)?).await,
        READ_BOT => read(tools, parse_args(args)?).await,
        CHANGE_BOT => change(tools, parse_args(args)?).await,
        PAUSE_BOT => pause(tools, parse_args(args)?).await,
        DELETE_BOT => delete(tools, parse_args(args)?).await,
        MESSAGE_BOT => message(tools, parse_args(args)?).await,
        RUN_ROUTINE => run_now(tools, parse_args(args)?).await,
        ADD_ROUTINE => add_routine(tools, parse_args(args)?).await,
        CHANGE_ROUTINE => change_routine(tools, parse_args(args)?).await,
        REMOVE_ROUTINE => remove_routine(tools, parse_args(args)?).await,
        other => anyhow::bail!("unknown Bot tool: {other}"),
    }
}

fn parse_when(args: WhenArgs) -> anyhow::Result<When> {
    const HELP: &str = "write `when` as {\"every_minutes\": 30} or {\"days\": [\"mon\", ...] | \"every day\" | \"weekdays\", \"at\": \"08:00\"}";
    match (args.every_minutes, args.days, args.at) {
        (Some(minutes), None, None) => {
            ensure!(minutes > 0, "`every_minutes` must be a positive number of minutes; {HELP}");
            Ok(When::Every { minutes })
        }
        (None, Some(days), Some(at)) => {
            let weekdays = parse_days(days)?;
            let (hour, minute) = parse_at(&at)?;
            Ok(When::Weekly {
                weekdays,
                hour,
                minute,
            })
        }
        (Some(_), _, _) | (None, Some(_), _) | (None, None, Some(_)) => {
            anyhow::bail!("a `when` uses either every_minutes alone, or days with at; {HELP}")
        }
        (None, None, None) => anyhow::bail!("`when` is missing; {HELP}"),
    }
}

fn parse_days(days: DaysArgs) -> anyhow::Result<Vec<Weekday>> {
    match days {
        DaysArgs::Named(name) => match name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase().as_str() {
            "every day" => Ok(vec![
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
                Weekday::Sat,
                Weekday::Sun,
            ]),
            "weekdays" => Ok(vec![
                Weekday::Mon,
                Weekday::Tue,
                Weekday::Wed,
                Weekday::Thu,
                Weekday::Fri,
            ]),
            _ => anyhow::bail!(
                "`days` must be a list such as [\"mon\", \"thu\"], or \"every day\" or \"weekdays\""
            ),
        },
        DaysArgs::Explicit(days) => days
            .into_iter()
            .map(|day| match day.trim().to_lowercase().as_str() {
                "mon" | "monday" => Ok(Weekday::Mon),
                "tue" | "tuesday" => Ok(Weekday::Tue),
                "wed" | "wednesday" => Ok(Weekday::Wed),
                "thu" | "thursday" => Ok(Weekday::Thu),
                "fri" | "friday" => Ok(Weekday::Fri),
                "sat" | "saturday" => Ok(Weekday::Sat),
                "sun" | "sunday" => Ok(Weekday::Sun),
                other => anyhow::bail!(
                    "unknown day {other:?}; use mon, tue, wed, thu, fri, sat or sun"
                ),
            })
            .collect(),
    }
}

fn parse_at(at: &str) -> anyhow::Result<(u8, u8)> {
    let at = at.trim();
    let (hour, minute) = at.split_once(':').ok_or_else(|| {
        anyhow::anyhow!("`at` must be a 24-hour time such as \"08:00\"")
    })?;
    ensure!(
        !hour.is_empty() && !minute.is_empty() && !minute.contains(':'),
        "`at` must be a 24-hour time such as \"08:00\""
    );
    let hour = hour
        .parse::<u8>()
        .map_err(|_| anyhow::anyhow!("`at` must be a 24-hour time such as \"08:00\""))?;
    let minute = minute
        .parse::<u8>()
        .map_err(|_| anyhow::anyhow!("`at` must be a 24-hour time such as \"08:00\""))?;
    ensure!(
        hour <= 23 && minute <= 59,
        "`at` must be a 24-hour time from 00:00 to 23:59"
    );
    Ok((hour, minute))
}

fn weekday_number(day: Weekday) -> u8 {
    match day {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

pub(super) fn plain_when(when: &When) -> String {
    match when {
        When::Every { minutes } => format!("every {minutes} minutes"),
        When::Weekly {
            weekdays,
            hour,
            minute,
        } => {
            let mut days = weekdays.clone();
            days.sort_by_key(|day| weekday_number(*day));
            days.dedup();
            let days = if days.len() == 7 {
                "every day".to_owned()
            } else if days.as_slice()
                == [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri]
            {
                "weekdays".to_owned()
            } else {
                days.iter()
                    .map(|day| weekday_name(*day))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            format!("{days} at {hour:02}:{minute:02}")
        }
    }
}

fn resolve_bot(bots: &[BotRecord], key: &str) -> anyhow::Result<BotRecord> {
    let key = key.trim();
    ensure!(!key.is_empty(), "bot is empty");
    if let Some(bot) = bots.iter().find(|bot| bot.id == key) {
        return Ok(bot.clone());
    }
    let named: Vec<&BotRecord> = bots
        .iter()
        .filter(|bot| bot.name.trim().eq_ignore_ascii_case(key))
        .collect();
    match named.as_slice() {
        [one] => Ok((*one).clone()),
        [] => anyhow::bail!(
            "no Bot matches {key:?} (use its id or exact name; try list_bots)"
        ),
        many => anyhow::bail!(
            "{} Bots are named {key:?}; use an id: {}",
            many.len(),
            many.iter()
                .map(|bot| format!("{} (id {})", bot.name, bot.id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn resolve_routine(routines: &[Routine], key: &str) -> anyhow::Result<Routine> {
    let key = key.trim();
    ensure!(!key.is_empty(), "routine is empty");
    if let Some(routine) = routines.iter().find(|routine| routine.id == key) {
        return Ok(routine.clone());
    }
    let named: Vec<&Routine> = routines
        .iter()
        .filter(|routine| routine.instruction.trim().eq_ignore_ascii_case(key))
        .collect();
    match named.as_slice() {
        [one] => Ok((*one).clone()),
        [] => anyhow::bail!(
            "no Routine of this Bot matches {key:?} (use its id or exact instruction)"
        ),
        many => anyhow::bail!(
            "{} Routines of this Bot have that instruction; use an id: {}",
            many.len(),
            many.iter()
                .map(|routine| routine.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

async fn all_bots(tools: &Tools) -> anyhow::Result<Vec<BotRecord>> {
    let value = tools.zeron.call(methods::LIST_BOTS, json!({})).await?;
    serde_json::from_value(value).context("ListBots: unexpected reply")
}

async fn routines_for(tools: &Tools, bot_id: Option<&str>) -> anyhow::Result<Vec<Routine>> {
    let params = bot_id.map_or_else(|| json!({}), |id| json!({ "botId": id }));
    let value = tools.zeron.call(methods::LIST_ROUTINES, params).await?;
    serde_json::from_value(value).context("ListRoutines: unexpected reply")
}

async fn find_bot(tools: &Tools, key: &str) -> anyhow::Result<BotRecord> {
    resolve_bot(&all_bots(tools).await?, key)
}

fn bot_busy(session: Option<&Session>) -> bool {
    session.is_some_and(|session| {
        matches!(
            session.activity_status(),
            SessionStatus::Working | SessionStatus::AwaitingInput
        ) || session.paused_for_quota()
    })
}

fn routine_view(routine: &Routine) -> Value {
    json!({
        "id": routine.id,
        "instruction": routine.instruction,
        "when": plain_when(&routine.when),
        "enabled": routine.enabled,
        "nextTime": routine.next_at,
        "lastOutcome": routine.last_run.as_ref().map(|run| run.outcome),
        "lastRunAt": routine.last_run.as_ref().map(|run| run.at),
    })
}

fn summarize(
    bot: &BotRecord,
    routines: &[Routine],
    spaces: &[Space],
    chats: &[zeron_proto::Chat],
    sessions: &[Session],
) -> Value {
    let project = bot
        .project_id
        .as_deref()
        .and_then(|id| spaces.iter().find(|space| space.id == id))
        .map(Space::display_name);
    let chat = chats.iter().find(|chat| chat.id == bot.chat_id);
    let session = chat.and_then(|chat| session_for(sessions, chat));
    json!({
        "id": bot.id,
        "name": bot.name,
        "mission": bot.mission,
        "project": project,
        "projectId": bot.project_id,
        "agent": bot.harness,
        "model": bot.model,
        "effort": bot.reasoning,
        "face": bot.face,
        "paused": bot.paused,
        "busy": bot_busy(session.as_ref()),
        "routines": routines.iter().filter(|routine| routine.bot_id == bot.id).map(routine_view).collect::<Vec<_>>(),
    })
}

async fn view_bot(tools: &Tools, bot: &BotRecord) -> anyhow::Result<Value> {
    let (routines, spaces, chats, sessions) = tokio::try_join!(
        routines_for(tools, Some(&bot.id)),
        tools.zeron.spaces(),
        tools.zeron.chats(),
        tools.zeron.sessions(),
    )?;
    Ok(summarize(bot, &routines, &spaces, &chats, &sessions))
}

async fn list(tools: &Tools) -> anyhow::Result<Value> {
    let (bots, routines, spaces, chats, sessions) = tokio::try_join!(
        all_bots(tools),
        routines_for(tools, None),
        tools.zeron.spaces(),
        tools.zeron.chats(),
        tools.zeron.sessions(),
    )?;
    let total = bots.len();
    Ok(json!({
        "total": total,
        "bots": bots.iter().map(|bot| summarize(bot, &routines, &spaces, &chats, &sessions)).collect::<Vec<_>>(),
    }))
}

async fn choose_harness(tools: &Tools, requested: Option<&str>) -> anyhow::Result<HarnessId> {
    let harnesses = tools.zeron.harnesses().await?;
    match requested {
        Some(raw) => {
            let harness: HarnessId = parse_enum("agent", raw).map_err(anyhow::Error::msg)?;
            ensure!(
                harnesses.iter().any(|candidate| candidate.id == harness && candidate.available()),
                "agent {raw:?} is not available (see list_agents)"
            );
            Ok(harness)
        }
        None => default_harness(&harnesses),
    }
}

fn requested_model(model: Option<&str>) -> anyhow::Result<Option<String>> {
    match model {
        Some(raw) => {
            let model = raw.trim();
            ensure!(!model.is_empty(), "model is empty");
            Ok(Some(model.to_owned()))
        }
        None => Ok(None),
    }
}

fn requested_effort(effort: Option<&str>) -> anyhow::Result<Option<ReasoningLevel>> {
    effort
        .map(str::trim)
        .filter(|effort| !effort.is_empty())
        .map(|effort| parse_enum("effort", effort).map_err(anyhow::Error::msg))
        .transpose()
}

async fn checked_model_effort(
    tools: &Tools,
    harness: HarnessId,
    model: Option<String>,
    effort: Option<ReasoningLevel>,
    effort_explicit: bool,
) -> anyhow::Result<(Option<String>, Option<ReasoningLevel>)> {
    let Some(model_id) = model else {
        return Ok((None, effort));
    };
    let models = tools.zeron.models(harness).await?;
    let model = models.iter().find(|candidate| candidate.id == model_id).ok_or_else(|| {
        let available = models
            .iter()
            .map(|candidate| candidate.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        anyhow::anyhow!(
            "model {model_id:?} is not offered by {}; available: {}",
            harness.as_str(),
            if available.is_empty() { "none" } else { &available }
        )
    })?;
    let effort = match effort {
        Some(level) if model.reasoning_levels.contains(&level) => Some(level),
        Some(level) if effort_explicit => {
            let available = model
                .reasoning_levels
                .iter()
                .map(|level| reasoning_word(*level))
                .collect::<Vec<_>>()
                .join(", ");
            anyhow::bail!(
                "model {:?} has no effort {:?}; available: {}",
                model.id,
                reasoning_word(level),
                if available.is_empty() { "none" } else { &available }
            );
        }
        Some(_) => None,
        None => None,
    };
    Ok((Some(model.id.clone()), effort))
}

fn reasoning_word(level: ReasoningLevel) -> String {
    serde_json::to_value(level)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn was_asked(response: &Value) -> bool {
    response
        .get("commandId")
        .and_then(Value::as_str)
        .is_some_and(|id| id.starts_with(zeron_proto::nemo::ASKED_PREFIX))
}

async fn create(tools: &Tools, args: CreateBotArgs) -> anyhow::Result<Value> {
    let project = match args.project.as_deref() {
        Some(project) => Some(tools.zeron.resolve_space(project).await?),
        None => None,
    };
    let harness = choose_harness(tools, args.agent.as_deref()).await?;
    let effort_explicit = args.effort.as_deref().is_some_and(|effort| !effort.trim().is_empty());
    let effort = requested_effort(args.effort.as_deref())?;
    let model = requested_model(args.model.as_deref())?;
    let (model, effort) = checked_model_effort(tools, harness, model, effort, effort_explicit).await?;
    let mut routines = Vec::with_capacity(args.routines.len());
    for routine in args.routines {
        routines.push(json!({
            "instruction": routine.instruction,
            "when": parse_when(routine.when)?,
            "enabled": true,
        }));
    }
    let face = args
        .face
        .as_deref()
        .map(str::trim)
        .filter(|face| !face.is_empty())
        .unwrap_or_else(|| face_for(&args.name))
        .to_owned();
    let created = tools
        .zeron
        .call(
            methods::CREATE_BOT,
            json!({
                "name": args.name,
                "face": face,
                "mission": args.mission,
                "projectId": project.as_ref().map(|project| &project.id),
                "harness": harness,
                "model": model,
                "reasoning": effort,
                "routines": routines,
            }),
        )
        .await?;
    if was_asked(&created) {
        return Ok(json!({
            "name": args.name,
            "created": false,
            "note": ASKED,
        }));
    }
    let bot: BotRecord = serde_json::from_value(created).context("CreateBot: unexpected reply")?;
    view_bot(tools, &bot).await
}

async fn read(tools: &Tools, args: ReadBotArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let mut reply = tools
        .read_chat(ReadChatArgs {
            chat: bot.chat_id.clone(),
            limit: Some(args.limit.unwrap_or(6).clamp(1, 40)),
            offset: 0,
            include_reasoning: false,
            include_tools: Some(false),
        })
        .await?;
    if let Some(object) = reply.as_object_mut() {
        object.insert("bot".into(), json!(bot.id));
        object.insert("name".into(), json!(bot.name));
    }
    Ok(reply)
}

async fn change(tools: &Tools, args: ChangeBotArgs) -> anyhow::Result<Value> {
    ensure!(
        args.name.is_some()
            || args.mission.is_some()
            || args.project.is_some()
            || args.agent.is_some()
            || args.model.is_some()
            || args.effort.is_some()
            || args.face.is_some(),
        "nothing to change on this Bot"
    );
    let old = find_bot(tools, &args.bot).await?;
    let name = args.name.unwrap_or_else(|| old.name.clone());
    let mission = args.mission.unwrap_or_else(|| old.mission.clone());
    let face = args.face.unwrap_or_else(|| old.face.clone());
    let project_id = match args.project.as_deref() {
        Some(project) => Some(tools.zeron.resolve_space(project).await?.id),
        None => old.project_id.clone(),
    };
    let harness = match args.agent.as_deref() {
        Some(agent) => choose_harness(tools, Some(agent)).await?,
        None => old.harness,
    };
    let agent_changed = harness != old.harness;
    let explicit_model = requested_model(args.model.as_deref())?;
    let explicit_effort = requested_effort(args.effort.as_deref())?;
    let effort_explicit = args
        .effort
        .as_deref()
        .is_some_and(|effort| !effort.trim().is_empty());
    let model = if explicit_model.is_some() || agent_changed {
        explicit_model
    } else {
        old.model.clone()
    };
    let effort = if explicit_effort.is_some() || agent_changed {
        explicit_effort
    } else {
        old.reasoning
    };
    let (model, effort) = checked_model_effort(tools, harness, model, effort, effort_explicit).await?;
    let changed = tools
        .zeron
        .call(
            methods::CHANGE_BOT,
            json!({
                "botId": old.id,
                "name": name,
                "face": face,
                "mission": mission,
                "projectId": project_id,
                "harness": harness,
                "model": model,
                "reasoning": effort,
            }),
        )
        .await?;
    let bot: BotRecord = serde_json::from_value(changed).context("ChangeBot: unexpected reply")?;
    view_bot(tools, &bot).await
}

async fn pause(tools: &Tools, args: PauseBotArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let changed = tools
        .zeron
        .call(
            methods::SET_BOT_PAUSED,
            json!({ "botId": bot.id, "paused": args.paused }),
        )
        .await?;
    let bot: BotRecord = serde_json::from_value(changed).context("SetBotPaused: unexpected reply")?;
    Ok(json!({ "bot": bot.id, "name": bot.name, "paused": bot.paused }))
}

async fn delete(tools: &Tools, args: BotArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let reply = tools
        .zeron
        .call(methods::DELETE_BOT, json!({ "botId": bot.id }))
        .await?;
    if was_asked(&reply) {
        return Ok(json!({
            "bot": bot.id,
            "name": bot.name,
            "deleted": false,
            "note": ASKED,
        }));
    }
    Ok(json!({ "bot": bot.id, "name": bot.name, "deleted": true }))
}

async fn message(tools: &Tools, args: MessageBotArgs) -> anyhow::Result<Value> {
    let text = args.text.trim();
    ensure!(!text.is_empty(), "text is empty");
    let bot = find_bot(tools, &args.bot).await?;
    let (chats, sessions) = tokio::try_join!(tools.zeron.chats(), tools.zeron.sessions())?;
    let chat = chats.iter().find(|chat| chat.id == bot.chat_id);
    let busy = bot_busy(chat.and_then(|chat| session_for(&sessions, chat)).as_ref());
    tools
        .zeron
        .call(
            methods::QUEUE_MESSAGE,
            json!({
                "chatId": bot.chat_id,
                "text": text,
                "holdForTurnEnd": true,
            }),
        )
        .await?;
    Ok(json!({
        "bot": bot.id,
        "name": bot.name,
        "delivery": if busy { "queued" } else { "sent" },
        "busy": busy,
    }))
}

async fn run_now(tools: &Tools, args: RoutineArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let routines = routines_for(tools, Some(&bot.id)).await?;
    let routine = resolve_routine(&routines, &args.routine)?;
    let ran = tools
        .zeron
        .call(methods::RUN_ROUTINE_NOW, json!({ "routineId": routine.id }))
        .await?;
    let routine: Routine = serde_json::from_value(ran).context("RunRoutineNow: unexpected reply")?;
    Ok(json!({
        "bot": bot.id,
        "name": bot.name,
        "routine": routine.id,
        "instruction": routine.instruction,
        "queued": true,
    }))
}

async fn add_routine(tools: &Tools, args: AddRoutineArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let when = parse_when(args.when)?;
    let reply = tools
        .zeron
        .call(
            methods::ADD_ROUTINE,
            json!({
                "botId": bot.id,
                "instruction": args.instruction,
                "when": when,
                "enabled": true,
            }),
        )
        .await?;
    if was_asked(&reply) {
        return Ok(json!({
            "bot": bot.id,
            "name": bot.name,
            "added": false,
            "note": ASKED,
        }));
    }
    let routine: Routine = serde_json::from_value(reply).context("AddRoutine: unexpected reply")?;
    Ok(json!({ "bot": bot.id, "name": bot.name, "routine": routine_view(&routine) }))
}

async fn change_routine(tools: &Tools, args: ChangeRoutineArgs) -> anyhow::Result<Value> {
    ensure!(
        args.instruction.is_some() || args.when.is_some() || args.enabled.is_some(),
        "nothing to change on this Routine"
    );
    let bot = find_bot(tools, &args.bot).await?;
    let routines = routines_for(tools, Some(&bot.id)).await?;
    let routine = resolve_routine(&routines, &args.routine)?;
    let mut params = json!({ "routineId": routine.id });
    if let Some(instruction) = args.instruction {
        params["instruction"] = json!(instruction);
    }
    if let Some(when) = args.when {
        params["when"] = json!(parse_when(when)?);
    }
    if let Some(enabled) = args.enabled {
        params["enabled"] = json!(enabled);
    }
    let reply = tools.zeron.call(methods::CHANGE_ROUTINE, params).await?;
    if was_asked(&reply) {
        return Ok(json!({
            "bot": bot.id,
            "name": bot.name,
            "routine": routine.id,
            "changed": false,
            "note": ASKED,
        }));
    }
    let routine: Routine = serde_json::from_value(reply).context("ChangeRoutine: unexpected reply")?;
    Ok(json!({ "bot": bot.id, "name": bot.name, "routine": routine_view(&routine) }))
}

async fn remove_routine(tools: &Tools, args: RoutineArgs) -> anyhow::Result<Value> {
    let bot = find_bot(tools, &args.bot).await?;
    let routines = routines_for(tools, Some(&bot.id)).await?;
    let routine = resolve_routine(&routines, &args.routine)?;
    tools
        .zeron
        .call(methods::DELETE_ROUTINE, json!({ "routineId": routine.id }))
        .await?;
    Ok(json!({
        "bot": bot.id,
        "name": bot.name,
        "routine": routine.id,
        "removed": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_accepts_the_three_easy_forms_and_explains_bad_ones() {
        assert_eq!(
            parse_when(WhenArgs {
                every_minutes: Some(30),
                days: None,
                at: None,
            })
            .unwrap(),
            When::Every { minutes: 30 }
        );
        assert_eq!(
            parse_when(WhenArgs {
                every_minutes: None,
                days: Some(DaysArgs::Named("weekdays".into())),
                at: Some("08:00".into()),
            })
            .unwrap(),
            When::Weekly {
                weekdays: vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri],
                hour: 8,
                minute: 0,
            }
        );
        assert_eq!(
            parse_when(WhenArgs {
                every_minutes: None,
                days: Some(DaysArgs::Explicit(vec!["mon".into(), "thu".into()])),
                at: Some("18:30".into()),
            })
            .unwrap(),
            When::Weekly {
                weekdays: vec![Weekday::Mon, Weekday::Thu],
                hour: 18,
                minute: 30,
            }
        );
        let bad = parse_when(WhenArgs {
            every_minutes: None,
            days: None,
            at: Some("8am".into()),
        })
        .unwrap_err()
        .to_string();
        assert!(bad.contains("every_minutes") && bad.contains("days") && bad.contains("at"), "{bad}");
    }

    #[test]
    fn schedules_read_plainly() {
        assert_eq!(plain_when(&When::Every { minutes: 45 }), "every 45 minutes");
        assert_eq!(
            plain_when(&When::Weekly {
                weekdays: vec![Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri],
                hour: 8,
                minute: 0,
            }),
            "weekdays at 08:00"
        );
        assert_eq!(
            plain_when(&When::Weekly {
                weekdays: vec![Weekday::Wed, Weekday::Mon],
                hour: 8,
                minute: 30,
            }),
            "Monday, Wednesday at 08:30"
        );
    }

    #[test]
    fn ambiguous_names_name_every_candidate() {
        let bot = |id: &str, name: &str| BotRecord {
            id: id.into(),
            name: name.into(),
            face: "default".into(),
            mission: "Watch".into(),
            project_id: None,
            harness: HarnessId::Codex,
            model: None,
            reasoning: None,
            chat_id: format!("bot-{id}"),
            paused: false,
            created_at: chrono::Utc::now(),
        };
        assert_eq!(resolve_bot(&[bot("one", "Scout")], "sCoUt").unwrap().id, "one");
        let error = resolve_bot(&[bot("one", "Scout"), bot("two", "scout")], "SCOUT")
            .unwrap_err()
            .to_string();
        assert!(error.contains("one") && error.contains("two"), "{error}");
    }
}
