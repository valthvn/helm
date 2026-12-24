//! What Nemo answers to one message, as it is written: `nemo.follow` names the message, `nemo.reply` holds the answer.
//! During a call, `nemo.reports` holds what Nemo says by themselves: what came of tasks, or of what the person allowed.

use std::cell::RefCell;

use serde_json::Value as Json;
use zgx_desktop::WindowContext;
use zgx_script::{ScriptHost, Shared, Value};

use crate::auth::text;

struct Follow {
    window: u64,
    chat: String,
    message: String,
    /// The id it went with, when it had to wait in the queue.
    sent_as: Option<String>,
    reply: Shared,
    reports_of: String,
    /// In milliseconds: what was told before is old news.
    reports_since: f64,
    reports: Shared,
}

/// How the messages Helm writes to Nemo are named (zeron_engine's delegation.rs and nemo_approvals.rs).
const FROM_HELM: [&str; 2] = ["delegated-", "answered-"];

thread_local! {
    static FOLLOWS: RefCell<Vec<Follow>> = const { RefCell::new(Vec::new()) };
}

pub fn install(cx: &mut WindowContext, host: &ScriptHost) {
    let window = FOLLOWS.with_borrow_mut(|follows| {
        let window = follows
            .iter()
            .map(|f| f.window + 1)
            .max()
            .unwrap_or_default();
        follows.push(Follow {
            window,
            chat: String::new(),
            message: String::new(),
            sent_as: None,
            reply: host.shared("nemo.reply", Value::Nil),
            reports_of: String::new(),
            reports_since: 0.,
            reports: host.shared("nemo.reports", Value::List(Vec::new().into())),
        });
        window
    });
    cx.on_closed(move || FOLLOWS.with_borrow_mut(|follows| follows.retain(|f| f.window != window)));
    // nil when the call is over.
    host.action("nemo.hear_reports", move |args| {
        let chat = args.field("chat").map(text).unwrap_or_default();
        FOLLOWS.with_borrow_mut(|follows| {
            if let Some(follow) = follows.iter_mut().find(|f| f.window == window && f.reports_of != chat) {
                (follow.reports_of, follow.reports_since) = (chat, now_ms());
                follow.reports.set(Value::List(Vec::new().into()));
            }
        });
    });
    host.action("nemo.follow", move |args| {
        let part = |key: &str| args.field(key).map(text).unwrap_or_default();
        FOLLOWS.with_borrow_mut(|follows| {
            if let Some(follow) = follows.iter_mut().find(|f| f.window == window) {
                (follow.chat, follow.message) = (part("chat"), part("message"));
                follow.sent_as = None;
                follow.reply.set(Value::Nil);
            }
        });
    });
}

fn now_ms() -> f64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.unwrap_or_default().as_millis() as f64
}

/// A message sent while Nemo was at work is queued under an id of its own.
pub(crate) fn queued(chat: &str, message: &str, id: &str) {
    FOLLOWS.with_borrow_mut(|follows| {
        for follow in follows.iter_mut().filter(|f| f.chat == chat && f.message == message) {
            follow.sent_as = Some(id.into());
        }
    });
}

/// `chat` is now made of `entries`.
pub(crate) fn heard<'a>(chat: &str, entries: impl Iterator<Item = &'a Json> + Clone) {
    let told: Vec<(Shared, Value)> = FOLLOWS.with_borrow(|follows| {
        (follows
            .iter()
            .filter(|f| f.chat == chat && !f.message.is_empty()))
        .filter_map(|f| {
            let id = f.sent_as.as_ref().unwrap_or(&f.message);
            let (words, done) = answer_to(id, entries.clone())?;
            let reply = Value::record([
                ("message", Value::from(f.message.as_str())),
                ("text", Value::from(words.as_str())),
                ("done", Value::Bool(done)),
            ]);
            Some((f.reply.clone(), reply))
        })
        .collect()
    });
    let reports: Vec<(Shared, Value)> = FOLLOWS.with_borrow(|follows| {
        (follows.iter().filter(|f| f.reports_of == chat))
            .map(|f| {
                let told = reports_since(f.reports_since, entries.clone()).into_iter();
                let list = told.map(|(id, words)| {
                    Value::record([("id", Value::from(id)), ("text", Value::from(words.as_str()))])
                });
                (f.reports.clone(), Value::List(list.collect::<Vec<_>>().into()))
            })
            .collect()
    });
    for (shared, reply) in told.into_iter().chain(reports) {
        if shared.signal().with_untracked(Value::clone) != reply {
            shared.set(reply);
        }
    }
}

fn reports_since<'a>(since: f64, entries: impl Iterator<Item = &'a Json> + Clone) -> Vec<(&'a str, String)> {
    (entries.clone())
        .filter(|e| e["role"] == "user" && e["createdAt"].as_f64().is_some_and(|at| at >= since))
        .filter_map(|e| e["id"].as_str().filter(|id| FROM_HELM.iter().any(|from| id.starts_with(from))))
        .filter_map(|id| {
            let (words, done) = answer_to(id, entries.clone())?;
            (done && !words.is_empty()).then_some((id, words))
        })
        .collect()
}

/// The words that came after `message` and before the next one, and whether they are all there.
fn answer_to<'a>(message: &str, entries: impl Iterator<Item = &'a Json>) -> Option<(String, bool)> {
    let mut words: Vec<&str> = Vec::new();
    let mut done = None;
    for entry in entries.skip_while(|e| e["id"] != message).skip(1) {
        match entry["role"].as_str() {
            Some("assistant") => {}
            Some("user") => {
                done = done.map(|_| true);
                break;
            }
            _ => continue,
        }
        done = Some(entry["status"] != "streaming");
        words.extend(
            (entry["parts"].as_array().into_iter().flatten())
                .filter(|part| part["kind"] == "text")
                .filter_map(|part| part["text"].as_str())
                .filter(|words| !words.trim().is_empty()),
        );
    }
    Some((words.join("\n\n"), done?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_nemo_reports_is_new_whole_and_not_an_answer_to_the_person() {
        let said = |id: &str, status: &str| json!({ "id": id, "role": "assistant", "status": status, "parts": [{ "kind": "text", "text": id }] });
        let asked = |id: &str, at: f64| json!({ "id": id, "role": "user", "createdAt": at, "parts": [] });
        let entries = [
            asked("delegated-old", 50.),
            said("The menu is done.", "complete"),
            asked("m1", 110.),
            said("Aye.", "complete"),
            asked("answered-1", 120.),
            said("It's kept.", "complete"),
            asked("delegated-2", 130.),
            said("The build", "streaming"),
        ];
        assert_eq!(reports_since(100., entries.iter()), [("answered-1", "It's kept.".to_owned())]);
    }

    #[test]
    fn the_answer_is_what_follows_the_message_up_to_the_next() {
        let entries = [
            json!({ "id": "u0", "role": "user", "parts": [] }),
            json!({ "id": "a0", "role": "assistant", "status": "complete", "parts": [{ "kind": "text", "text": "Before." }] }),
            json!({ "id": "u1", "role": "user", "parts": [] }),
            json!({ "id": "a1", "role": "assistant", "status": "streaming", "parts": [
                { "kind": "reasoning", "text": "hm" },
                { "kind": "text", "text": "On it." },
                { "kind": "tool", "text": "start_task" },
                { "kind": "text", "text": "Claude has" },
            ] }),
            json!({ "id": "u2", "role": "user", "parts": [] }),
            json!({ "id": "a2", "role": "assistant", "status": "complete", "parts": [{ "kind": "text", "text": "After." }] }),
        ];
        assert_eq!(answer_to("u1", entries[..3].iter()), None, "nothing yet");
        assert_eq!(
            answer_to("u1", entries[..4].iter()),
            Some(("On it.\n\nClaude has".into(), false))
        );
        assert_eq!(
            answer_to("u1", entries.iter()),
            Some(("On it.\n\nClaude has".into(), true))
        );
        assert_eq!(
            answer_to("u0", entries.iter()),
            Some(("Before.".into(), true))
        );
        assert_eq!(answer_to("gone", entries.iter()), None);
    }
}
