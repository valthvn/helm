//! What Nemo answers to one message, as it is written: `nemo.follow` names the message, `nemo.reply` holds the answer.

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
}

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
        });
        window
    });
    cx.on_closed(move || FOLLOWS.with_borrow_mut(|follows| follows.retain(|f| f.window != window)));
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
    for (shared, reply) in told {
        if shared.signal().with_untracked(Value::clone) != reply {
            shared.set(reply);
        }
    }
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
