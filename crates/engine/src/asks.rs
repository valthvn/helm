//! What an agent asks before it acts: how long it waits, and what the person allowed for the whole Task.

use std::borrow::Borrow;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use zeron_doc::{MessagePart, SessionMessageEntry};
use zeron_proto::{ApprovalSubject, AskState};

/// How long a request waits before nobody being there counts as a refusal.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// The same, for what the same turn asks after that.
const PATIENCE_LEFT: Duration = Duration::from_secs(2 * 60);

pub(crate) struct Patience(AtomicU64);

impl Default for Patience {
    fn default() -> Self {
        Self(AtomicU64::new(PATIENCE.as_millis() as u64))
    }
}

impl Patience {
    pub(crate) fn set(&self, patience: Duration) {
        self.0.store(patience.as_millis() as u64, Ordering::Relaxed);
    }

    pub(crate) fn get(&self, nobody_answered: bool) -> Duration {
        let patience = Duration::from_millis(self.0.load(Ordering::Relaxed));
        if nobody_answered { patience.min(PATIENCE_LEFT) } else { patience }
    }
}

/// What the person allowed for the whole of this Task, from its own conversation. A forked Task starts with nothing: what
/// was allowed in the first was for the first.
pub(crate) fn allowed_for_task(entries: &[impl Borrow<SessionMessageEntry>]) -> HashSet<ApprovalSubject> {
    entries
        .iter()
        .map(|entry| entry.borrow())
        .rev()
        .take_while(|entry| !entry.parts.iter().any(|part| matches!(part, MessagePart::Fork { .. })))
        .flat_map(|entry| &entry.parts)
        .filter_map(|part| match part {
            MessagePart::Input { questions, record: Some(record), .. } if record.state == AskState::AcceptedForTask => {
                questions.first()?.subject.clone()
            }
            _ => None,
        })
        .filter(|subject| !subject.kind.is_protected())
        .collect()
}

/// What the person allowed for this Task, each with the last request that did, oldest first.
pub(crate) fn allowed_list(entries: &[impl Borrow<SessionMessageEntry>]) -> Vec<(String, ApprovalSubject)> {
    let live = allowed_for_task(entries);
    let mut found: Vec<(String, ApprovalSubject)> = Vec::new();
    for part in entries.iter().rev().flat_map(|entry| entry.borrow().parts.iter().rev()) {
        if let MessagePart::Input { request_id, questions, record: Some(record), .. } = part
            && record.state == AskState::AcceptedForTask
            && let Some(subject) = questions.first().and_then(|q| q.subject.as_ref())
            && live.contains(subject)
            && !found.iter().any(|(_, known)| known == subject)
        {
            found.push((request_id.clone(), subject.clone()));
        }
    }
    found.reverse();
    found
}

/// The requests that allow the same thing for the Task as `request` does: taking it back takes back each.
pub(crate) fn allowing_the_same(entries: &[impl Borrow<SessionMessageEntry>], request: &str) -> Option<(ApprovalSubject, Vec<String>)> {
    let asked = |part: &MessagePart| match part {
        MessagePart::Input { request_id, questions, record: Some(record), .. } if record.state == AskState::AcceptedForTask => {
            Some((request_id.clone(), questions.first()?.subject.clone()?))
        }
        _ => None,
    };
    let all: Vec<_> = entries.iter().flat_map(|entry| &entry.borrow().parts).filter_map(asked).collect();
    let subject = all.iter().find(|(id, _)| id == request)?.1.clone();
    let same = all.into_iter().filter(|(_, s)| *s == subject).map(|(id, _)| id).collect();
    Some((subject, same))
}

/// Whether nobody answered something this conversation asked since the message `since`.
pub(crate) fn went_unanswered(entries: &[impl Borrow<SessionMessageEntry>], since: &str) -> bool {
    entries
        .iter()
        .map(|entry| entry.borrow())
        .rev()
        .take_while(|entry| entry.id != since)
        .flat_map(|entry| &entry.parts)
        .any(|part| {
            matches!(part, MessagePart::Input { record: Some(record), .. } if record.state == AskState::Expired)
        })
}

const YES: [&str; 22] = [
    "oui", "ouais", "ok", "okay", "accord", "vas", "allez", "accepte", "accepter", "autorise", "autoriser", "yes", "yeah",
    "yep", "sure", "ahead", "allow", "approve", "accept", "好", "可以", "是",
];
const NO: [&str; 23] = [
    "non", "ne", "n", "pas", "jamais", "refuse", "refuser", "arrête", "attends", "annule", "no", "not", "don", "dont",
    "never", "deny", "stop", "wait", "cancel", "but", "mais", "不", "别",
];
/// A longer sentence says more than yes or no.
const MOST_WORDS: usize = 12;

/// The person's plain yes or no, when that is all they said. Anything mixed or longer is neither.
pub(crate) fn plain_answer(text: &str) -> Option<bool> {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() || words.len() > MOST_WORDS {
        return None;
    }
    let said = |list: &[&str]| {
        words.iter().any(|word| {
            list.iter().any(|known| word == known || (!known.is_ascii() && known.chars().count() == 1 && word.contains(known)))
        })
    };
    match (said(&YES), said(&NO)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeron_proto::{ApprovalKind, AskRecord, UserInputQuestion};

    #[test]
    fn only_a_plain_yes_is_one() {
        for yes in ["Oui", "oui, vas-y", "Ok pour la tâche Corriger la page", "Yes, go ahead.", "d'accord", "好的", "可以"] {
            assert_eq!(plain_answer(yes), Some(true), "{yes}");
        }
        for no in ["non", "Non, arrête", "no", "ne fais pas ça", "refuse", "不可以"] {
            assert_ne!(plain_answer(no), Some(true), "{no}");
        }
        for neither in [
            "oui mais pas maintenant",
            "yes but not on main",
            "qu'est-ce qu'elle demande ?",
            "",
            "ok alors explique moi ce que fait cette commande et pourquoi elle veut la lancer",
        ] {
            assert_eq!(plain_answer(neither), None, "{neither}");
        }
    }

    fn entry(id: &str, parts: Vec<MessagePart>) -> SessionMessageEntry {
        serde_json::from_value(serde_json::json!({
            "id": id, "role": "assistant", "parts": parts, "createdAt": 1, "deviceId": "d"
        }))
        .unwrap()
    }

    fn asked(target: &str, kind: ApprovalKind, state: AskState) -> MessagePart {
        let question = UserInputQuestion {
            context: None,
            subject: Some(ApprovalSubject { kind, target: target.into(), content: None }),
            note: None,
            id: "q".into(),
            header: "Approve command".into(),
            question: "Allow it?".into(),
            options: vec!["Yes".into(), "No".into()],
            multi_select: false,
            prefill: None,
            multiline: false,
        };
        MessagePart::Input {
            id: format!("in-{target}"),
            request_id: target.into(),
            questions: vec![question],
            resolved: true,
            answers: None,
            record: Some(AskRecord { state, asked_at: 1, until: None, by: None, at: None }),
        }
    }

    #[test]
    fn a_task_keeps_what_it_was_allowed_and_a_fork_doesnt() {
        use AskState::*;
        let first = entry(
            "a",
            vec![
                asked("cargo test", ApprovalKind::Command, AcceptedForTask),
                asked("cargo run", ApprovalKind::Command, Accepted),
                asked("ana", ApprovalKind::Send, AcceptedForTask),
            ],
        );
        let kept = allowed_for_task(std::slice::from_ref(&first));
        assert_eq!(kept.iter().map(|s| s.target.as_str()).collect::<Vec<_>>(), ["cargo test"]);
        assert_eq!(allowed_list(std::slice::from_ref(&first))[0].0, "cargo test");
        let again = entry("a2", vec![asked("cargo test", ApprovalKind::Command, AcceptedForTask)]);
        assert_eq!(allowed_list(&[first.clone(), again.clone()]).len(), 1, "listed once");
        let (_, same) = allowing_the_same(&[first.clone(), again], "cargo test").unwrap();
        assert_eq!(same.len(), 2, "and taken back everywhere");
        assert!(allowing_the_same(std::slice::from_ref(&first), "cargo run").is_none());
        let fork = entry(
            "fork:b",
            vec![MessagePart::Fork { id: "f".into(), source_chat_id: "a".into(), source_title: "A".into() }],
        );
        assert!(allowed_for_task(&[first, fork]).is_empty());
    }

    #[test]
    fn only_what_expired_since_the_message_counts() {
        let old = entry("a", vec![asked("x", ApprovalKind::Command, AskState::Expired)]);
        let message = entry("routine", vec![]);
        let refused = entry("b", vec![asked("y", ApprovalKind::Command, AskState::Refused)]);
        assert!(!went_unanswered(&[old.clone(), message.clone(), refused], "routine"));
        assert!(went_unanswered(&[message, old], "routine"));
    }
}
