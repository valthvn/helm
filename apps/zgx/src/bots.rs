//! Bots and their Routines, as the desktop interface sees them: the engine's snapshot, each
//! Bot's short state, and the calls the person makes from the Bot screens.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use chrono::Utc;
use serde_json::{Value as Json, json};
use zgx_desktop::WindowContext;
use zgx_script::{ScriptHost, Shared, Value};

use crate::auth::text;
use crate::engine::{self, lists, rpc::Watch};

const STALE_SECONDS: i64 = 45;
const PREVIEW_MARKERS: [(&str, &str); 2] = [("(nothing new)", "nothing_new"), ("(waiting for you)", "waiting")];

#[derive(Clone, Copy)]
enum Slot {
    Snapshot,
    Chats,
    Live,
}

#[derive(Default)]
struct Bots {
    shared: RefCell<Vec<(u64, Shared)>>,
    next_window: Cell<u64>,
    watching: Cell<bool>,
    heard: Cell<bool>,
    snapshot: RefCell<Json>,
    chats: RefCell<Json>,
    live: RefCell<Json>,
    watches: RefCell<Vec<Watch>>,
    listening: RefCell<Vec<lists::Listening>>,
}

fn list_of(value: &Json) -> &[Json] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn seconds(value: &Json) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number as i64))
        .or_else(|| {
            value
                .as_str()
                .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
                .map(|stamp| stamp.timestamp())
        })
}

fn moment(value: &Json) -> Option<i64> {
    value
        .as_str()
        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
        .map(|stamp| stamp.timestamp_millis())
        .or_else(|| seconds(value).map(|at| at * 1000))
}

fn newest_live<'a>(live: &'a [Json], chat_id: &str) -> Option<&'a Json> {
    live.iter()
        .filter(|row| row["chatId"].as_str() == Some(chat_id))
        .max_by_key(|row| seconds(&row["updatedAt"]).unwrap_or(0))
}

fn live_state(bot: &Json, live: &[Json], now: i64) -> Option<&'static str> {
    let chat_id = bot["chatId"].as_str()?;
    let row = newest_live(live, chat_id)?;
    let fresh = seconds(&row["updatedAt"]).is_some_and(|at| now - at <= STALE_SECONDS);
    if !fresh {
        return None;
    }
    if row["status"].as_str() == Some("working") {
        return Some("working");
    }
    if row["status"].as_str() == Some("awaitingInput") || !row["waiting"].is_null() {
        return Some("waiting");
    }
    None
}

fn last_routine_waiting(routines: &[Json], bot_id: &str, chat: Option<&Json>) -> bool {
    let mut latest: Option<(i64, &str)> = None;
    for routine in routines
        .iter()
        .filter(|routine| routine["botId"].as_str() == Some(bot_id))
    {
        let Some(run) = routine.get("lastRun").filter(|run| run.is_object()) else {
            continue;
        };
        let Some(at) = moment(&run["at"]) else {
            continue;
        };
        if latest.is_none_or(|(was, _)| at > was) {
            latest = Some((at, run["outcome"].as_str().unwrap_or_default()));
        }
    }
    let Some((at, "waitingForPerson")) = latest else {
        return false;
    };
    let routine_prompt = chat
        .and_then(|chat| chat["lastMessagePreview"].as_str())
        .is_some_and(|preview| preview.trim_start().starts_with("[Helm routine]"));
    let answered = !routine_prompt
        && chat
            .and_then(|chat| moment(&chat["lastMessageAt"]))
            .is_some_and(|last| last > at);
    !answered
}

fn preview_of(raw: Option<&str>) -> (Option<String>, Option<&'static str>) {
    let Some(raw) = raw else { return (None, None) };
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return (None, None);
    }
    if text.starts_with("[Helm routine]") {
        return (None, Some("routine"));
    }
    if let Some(at) = text.rfind('(') {
        let tail = &text[at..];
        for (marker, kind) in PREVIEW_MARKERS {
            if tail == marker || (tail.len() >= 4 && marker.starts_with(tail)) {
                let before = text[..at].trim_end();
                if before.is_empty() {
                    return (None, Some(kind));
                }
                return (Some(before.to_owned()), None);
            }
        }
    }
    (Some(text), None)
}

fn unread_count(chat: Option<&Json>) -> u32 {
    let Some(chat) = chat else { return 0 };
    let Some(last) = seconds(&chat["lastMessageAt"]) else {
        return 0;
    };
    let seen = seconds(&chat["lastSeenAt"]).unwrap_or(0);
    u32::from(last > seen && last > 0)
}

fn next_at(routines: &[Json], bot_id: &str) -> Option<i64> {
    routines
        .iter()
        .filter(|routine| {
            routine["botId"].as_str() == Some(bot_id)
                && routine["enabled"].as_bool().unwrap_or(false)
        })
        .filter_map(|routine| seconds(&routine["nextAt"]))
        .min()
}

fn routine_value(routine: &Json) -> Json {
    let mut out = json!({
        "id": routine["id"].clone(),
        "bot_id": routine["botId"].clone(),
        "instruction": routine["instruction"].clone(),
        "when": routine["when"].clone(),
        "enabled": routine["enabled"].as_bool().unwrap_or(false),
        "next_at": seconds(&routine["nextAt"]).map_or(Json::Null, |at| json!(at)),
        "last_run": Json::Null,
    });
    if let Some(run) = routine.get("lastRun").filter(|run| run.is_object()) {
        let mut kept = serde_json::Map::new();
        if let Some(at) = seconds(&run["at"]) {
            kept.insert("at".into(), json!(at));
        }
        if let Some(outcome) = run["outcome"].as_str() {
            kept.insert("outcome".into(), json!(outcome));
        }
        out["last_run"] = Json::Object(kept);
    }
    out
}

fn bot_value(
    bot: &Json,
    routines: &[Json],
    chats: &HashMap<&str, &Json>,
    live: &[Json],
    now: i64,
) -> Json {
    let id = bot["id"].as_str().unwrap_or_default();
    let chat_id = bot["chatId"].as_str().unwrap_or_default();
    let chat = chats.get(chat_id).copied();
    let state = live_state(bot, live, now).or_else(|| {
        (last_routine_waiting(routines, id, chat) && !bot["paused"].as_bool().unwrap_or(false))
            .then_some("waiting")
    });
    let (preview, preview_kind) = preview_of(chat.and_then(|chat| chat["lastMessagePreview"].as_str()));
    json!({
        "id": bot["id"].clone(),
        "name": bot["name"].clone(),
        "face": bot["face"].clone(),
        "mission": bot["mission"].clone(),
        "project_id": bot["projectId"].clone(),
        "harness": bot["harness"].clone(),
        "model": bot["model"].clone(),
        "reasoning": bot["reasoning"].clone(),
        "chat_id": bot["chatId"].clone(),
        "paused": bot["paused"].as_bool().unwrap_or(false),
        "created_at": seconds(&bot["createdAt"]).map_or(Json::Null, |at| json!(at)),
        "state": state.map_or(Json::Null, |state| json!(state)),
        "unread": unread_count(chat),
        "next_at": next_at(routines, id).map_or(Json::Null, |at| json!(at)),
        "preview": preview.map_or(Json::Null, Json::String),
        "preview_kind": preview_kind.map_or(Json::Null, |kind| json!(kind)),
    })
}

impl Bots {
    fn value(&self) -> Json {
        let now = Utc::now().timestamp();
        let snapshot = self.snapshot.borrow();
        let bots = list_of(&snapshot["bots"]);
        let routines = list_of(&snapshot["routines"]);
        let chats = self.chats.borrow();
        let live_rows = self.live.borrow();
        let mut chat_by_id: HashMap<&str, &Json> = HashMap::new();
        for chat in chats.as_array().into_iter().flatten() {
            if let Some(id) = chat["id"].as_str() {
                chat_by_id.insert(id, chat);
            }
        }
        let live = list_of(&live_rows);
        let views: Vec<Json> = bots
            .iter()
            .map(|bot| bot_value(bot, routines, &chat_by_id, live, now))
            .collect();
        let routine_views: Vec<Json> = routines.iter().map(routine_value).collect();
        json!({
            "state": if self.heard.get() { "ready" } else { "loading" },
            "bots": views,
            "routines": routine_views,
        })
    }

    fn publish(&self) {
        let value = self.value();
        for (_, shared) in self.shared.borrow().iter() {
            shared.set(crate::plugins::json_value(&value));
        }
    }

    fn heard(&self, slot: Slot, item: Json) {
        match slot {
            Slot::Snapshot => {
                *self.snapshot.borrow_mut() = item;
                self.heard.set(true);
            }
            Slot::Chats => {
                *self.chats.borrow_mut() = item;
            }
            Slot::Live => {
                *self.live.borrow_mut() = item;
            }
        }
        self.publish();
    }

    fn connect(self: &Rc<Self>, rpc: &engine::rpc::Rpc) {
        self.heard.set(false);
        self.publish();

        let heard = Rc::downgrade(self);
        let snapshot = rpc.watch("WatchBots", json!({}), move |item| {
            if let Some(bots) = heard.upgrade() {
                bots.heard(Slot::Snapshot, item);
            }
        });
        let mut watches = vec![snapshot];
        let mut listening = Vec::new();
        for (method, slot) in [("WatchChats", Slot::Chats), ("WatchSessions", Slot::Live)] {
            let heard = Rc::downgrade(self);
            listening.push(lists::listen(rpc, method, move |frame| {
                if let Some(bots) = heard.upgrade() {
                    bots.heard(slot, frame.list.clone());
                }
            }));
        }
        watches.shrink_to_fit();
        *self.watches.borrow_mut() = watches;
        *self.listening.borrow_mut() = listening;
    }
}

thread_local! {
    static BOTS: Rc<Bots> = Rc::new(Bots::default());
}

fn field(args: &Value, key: &str) -> Option<String> {
    args.field(key).map(text).filter(|value| !value.is_empty())
}

fn bot_params(args: &Value) -> Json {
    json!({
        "name": field(args, "name").unwrap_or_default(),
        "face": field(args, "face").unwrap_or_default(),
        "mission": field(args, "mission").unwrap_or_default(),
        "projectId": field(args, "project_id"),
        "harness": field(args, "harness").unwrap_or_default(),
        "model": field(args, "model"),
        "reasoning": field(args, "reasoning"),
    })
}

fn when_of(args: &Value) -> Json {
    args.field("when")
        .map(crate::plugins::value_json)
        .unwrap_or(Json::Null)
}

async fn call(method: &'static str, params: Json) -> Result<Value, String> {
    let answer = engine::get()
        .call(method, params)
        .await
        .map_err(|error| error.to_string())?;
    Ok(crate::plugins::json_value(&answer))
}

async fn first_request(rpc: &engine::rpc::Rpc, chat_id: &str) -> Result<String, String> {
    let (tx, mut rx) = zgx::task::latest::<Json>();
    let _watch = rpc.watch(
        "WatchDocMessages",
        json!({ "chatId": chat_id }),
        move |item| {
            tx.send(item);
        },
    );
    let Ok(Some(frame)) = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await else {
        return Err("missing".into());
    };
    let entries = frame
        .get("reset")
        .and_then(Json::as_array)
        .ok_or_else(|| "missing".to_string())?;
    for entry in entries {
        if entry["role"].as_str() != Some("user") {
            continue;
        }
        let text = entry["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| part["kind"].as_str() == Some("text"))
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let text = text.trim();
        if !text.is_empty() {
            return Ok(text.to_owned());
        }
    }
    Err("missing".into())
}

pub fn install(cx: &mut WindowContext, host: &ScriptHost) {
    let bots = BOTS.with(Rc::clone);
    let window = bots.next_window.get();
    bots.next_window.set(window + 1);
    bots.shared
        .borrow_mut()
        .push((window, host.shared("bots", crate::plugins::json_value(&bots.value()))));
    let weak = Rc::downgrade(&bots);
    cx.on_closed(move || {
        if let Some(bots) = weak.upgrade() {
            bots.shared.borrow_mut().retain(|(w, _)| *w != window);
        }
    });

    if !bots.watching.replace(true) {
        let weak = Rc::downgrade(&bots);
        engine::get().on_connect(move |rpc| {
            if let Some(bots) = weak.upgrade() {
                bots.connect(rpc);
            }
        });
    }

    host.async_action("bots.create", move |args| {
        async move { call("CreateBot", bot_params(&args)).await }
    });
    host.async_action("bots.change", move |args| {
        let mut params = bot_params(&args);
        params["botId"] = json!(field(&args, "bot_id"));
        async move { call("ChangeBot", params).await }
    });
    host.async_action("bots.set_paused", move |args| {
        let params = json!({
            "botId": field(&args, "bot_id").unwrap_or_default(),
            "paused": args.field("paused").is_some_and(Value::truthy),
        });
        async move { call("SetBotPaused", params).await }
    });
    host.async_action("bots.delete", move |args| {
        let params = json!({ "botId": field(&args, "bot_id").unwrap_or_default() });
        async move { call("DeleteBot", params).await }
    });
    host.async_action("bots.add_routine", move |args| {
        let params = json!({
            "botId": field(&args, "bot_id").unwrap_or_default(),
            "instruction": field(&args, "instruction").unwrap_or_default(),
            "when": when_of(&args),
            "enabled": args.field("enabled").is_none_or(Value::truthy),
        });
        async move { call("AddRoutine", params).await }
    });
    host.async_action("bots.change_routine", move |args| {
        let params = json!({
            "routineId": field(&args, "routine_id").unwrap_or_default(),
            "instruction": field(&args, "instruction").unwrap_or_default(),
            "when": when_of(&args),
        });
        async move { call("ChangeRoutine", params).await }
    });
    host.async_action("bots.set_routine_enabled", move |args| {
        let params = json!({
            "routineId": field(&args, "routine_id").unwrap_or_default(),
            "enabled": args.field("enabled").is_some_and(Value::truthy),
        });
        async move { call("SetRoutineEnabled", params).await }
    });
    host.async_action("bots.delete_routine", move |args| {
        let params = json!({ "routineId": field(&args, "routine_id").unwrap_or_default() });
        async move { call("DeleteRoutine", params).await }
    });
    host.async_action("bots.run_now", move |args| {
        let params = json!({ "routineId": field(&args, "routine_id").unwrap_or_default() });
        async move { call("RunRoutineNow", params).await }
    });
    host.async_action("bots.memory", move |args| {
        let params = json!({
            "botId": field(&args, "bot_id").unwrap_or_default(),
            "forget": field(&args, "forget"),
        });
        async move { call("BotMemory", params).await }
    });
    host.async_action("bots.task_request", move |id| {
        let id = text(&id);
        async move {
            if id.is_empty() {
                return Err("missing".into());
            }
            let Some(rpc) = engine::get().connection(Duration::from_secs(5)).await else {
                return Err("offline".into());
            };
            first_request(&rpc, &id).await.map(|text| Value::from(text.as_str()))
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_previews_strip_markers_and_never_show_routine_prompts() {
        assert_eq!(
            preview_of(Some("Trois nouveautés tiennent en une ligne.\n\n(nothing new)")),
            (Some("Trois nouveautés tiennent en une ligne.".to_owned()), None)
        );
        assert_eq!(
            preview_of(Some("(nothing new)")),
            (None, Some("nothing_new"))
        );
        assert_eq!(
            preview_of(Some("(waiting for you)")),
            (None, Some("waiting"))
        );
        assert_eq!(
            preview_of(Some("\n[Helm routine]\n\nThis is Helm, not the person.\n\n<routine>Check</routine>")),
            (None, Some("routine"))
        );
        assert_eq!(
            preview_of(Some("Plus rien à signaler (nothing n")),
            (Some("Plus rien à signaler".to_owned()), None)
        );
        assert_eq!(
            preview_of(Some("Voir le diff (enfin)")),
            (Some("Voir le diff (enfin)".to_owned()), None)
        );
    }

    #[test]
    fn bots_carry_preview_kinds_when_nothing_remains() {
        let bot_view = |preview: &str| {
            let bot = json!({
                "id": "b1",
                "name": "Veille",
                "face": "veille",
                "mission": "Surveiller",
                "chatId": "bot-b1",
                "paused": false,
            });
            let chat = json!({ "id": "bot-b1", "lastMessagePreview": preview });
            let mut chats: HashMap<&str, &Json> = HashMap::new();
            chats.insert("bot-b1", &chat);
            bot_value(&bot, &[], &chats, &[], 0)
        };
        let view = bot_view("(nothing new)");
        assert_eq!(view["preview"], Json::Null);
        assert_eq!(view["preview_kind"], "nothing_new");

        let view = bot_view("(waiting for you)");
        assert_eq!(view["preview_kind"], "waiting");

        let view = bot_view("Une nouveauté\n\n(waiting for you)");
        assert_eq!(view["preview"], "Une nouveauté");
        assert_eq!(view["preview_kind"], Json::Null);
    }

    #[test]
    fn a_person_answer_after_a_waiting_routine_clears_waiting() {
        let routines = vec![json!({
            "botId": "b1",
            "lastRun": { "at": "2026-12-25T10:00:00.500Z", "outcome": "waitingForPerson" },
        })];
        assert!(last_routine_waiting(&routines, "b1", None));
        let same = json!({
            "lastMessageAt": "2026-12-25T10:00:00.400Z",
            "lastMessagePreview": "(waiting for you)",
        });
        assert!(last_routine_waiting(&routines, "b1", Some(&same)));
        let next_routine = json!({
            "lastMessageAt": "2026-12-25T10:00:01.000Z",
            "lastMessagePreview": "[Helm routine]\n\nThis is Helm, not the person.",
        });
        assert!(last_routine_waiting(&routines, "b1", Some(&next_routine)));
        let answered = json!({
            "lastMessageAt": "2026-12-25T10:00:02.000Z",
            "lastMessagePreview": "Oui, je m'en occupe",
        });
        assert!(!last_routine_waiting(&routines, "b1", Some(&answered)));
    }
}
