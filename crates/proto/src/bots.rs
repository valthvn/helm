//! Bots and the Routines they carry out on the person's own computer.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{AccessMode, HarnessId, ReasoningLevel, SandboxLevel};

pub const BOT_CHAT_PREFIX: &str = "bot-";
/// Marks a run as belonging to a Bot's own conversation.
pub const BOT_ENV: &str = "HELM_ADE_BOT";
pub const MIN_EVERY_MINUTES: u32 = 5;
/// What every Bot runs with. It is Helm's to set, not the conversation's.
pub const BOT_ACCESS: (SandboxLevel, AccessMode) = (SandboxLevel::ReadOnly, AccessMode::Supervised);

pub fn chat_id_for_bot(bot_id: &str) -> String {
    format!("{BOT_CHAT_PREFIX}{bot_id}")
}

pub fn is_bot_chat(chat_id: &str) -> bool {
    chat_id
        .strip_prefix(BOT_CHAT_PREFIX)
        .is_some_and(|id| !id.is_empty())
}

pub fn bot_id_from_chat(chat_id: &str) -> Option<&str> {
    chat_id
        .strip_prefix(BOT_CHAT_PREFIX)
        .filter(|id| !id.is_empty())
}

/// A lasting helper with one conversation, its own memory and Routines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bot {
    pub id: String,
    pub name: String,
    /// The key of the face the interface draws for this Bot.
    pub face: String,
    pub mission: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub harness: HarnessId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningLevel>,
    pub chat_id: String,
    pub paused: bool,
    pub created_at: DateTime<Utc>,
}

/// An instruction a Bot carries out by itself at set times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Routine {
    pub id: String,
    pub bot_id: String,
    pub instruction: String,
    pub when: When,
    pub enabled: bool,
    pub next_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<RoutineRun>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutineRun {
    pub at: DateTime<Utc>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// When a Routine runs, in the computer's local time for weekly times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum When {
    Every {
        minutes: u32,
    },
    Weekly {
        weekdays: Vec<Weekday>,
        hour: u8,
        minute: u8,
    },
}

impl When {
    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Every { minutes } if *minutes < MIN_EVERY_MINUTES => {
                Err("a Routine runs at least every 5 minutes")
            }
            Self::Weekly {
                weekdays,
                hour,
                minute,
            } => {
                if weekdays.is_empty() {
                    return Err("choose at least one weekday");
                }
                if weekdays
                    .iter()
                    .enumerate()
                    .any(|(i, day)| weekdays[..i].contains(day))
                {
                    return Err("each weekday may be chosen only once");
                }
                if *hour > 23 || *minute > 59 {
                    return Err(
                        "a weekly Routine needs an hour from 0 to 23 and a minute from 0 to 59",
                    );
                }
                Ok(())
            }
            Self::Every { .. } => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    FoundSomething,
    NothingNew,
    Failed,
    WaitingForPerson,
}

/// The whole of what the person has for Bots, sent on every change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotsSnapshot {
    pub bots: Vec<Bot>,
    pub routines: Vec<Routine>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_validate_their_minutes_and_local_time() {
        assert!(When::Every { minutes: 5 }.validate().is_ok());
        assert!(When::Every { minutes: 4 }.validate().is_err());
        assert!(
            When::Weekly {
                weekdays: vec![Weekday::Mon],
                hour: 9,
                minute: 30
            }
            .validate()
            .is_ok()
        );
        assert!(
            When::Weekly {
                weekdays: vec![],
                hour: 9,
                minute: 30
            }
            .validate()
            .is_err()
        );
        assert!(
            When::Weekly {
                weekdays: vec![Weekday::Mon, Weekday::Mon],
                hour: 9,
                minute: 30
            }
            .validate()
            .is_err()
        );
        assert!(
            When::Weekly {
                weekdays: vec![Weekday::Mon],
                hour: 24,
                minute: 0
            }
            .validate()
            .is_err()
        );
        assert!(
            When::Weekly {
                weekdays: vec![Weekday::Mon],
                hour: 9,
                minute: 60
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn only_bot_prefixed_chats_are_bot_chats() {
        assert!(is_bot_chat("bot-123"));
        assert!(!is_bot_chat("bot-"));
        assert!(!is_bot_chat("task-bot-123"));
        assert_eq!(bot_id_from_chat("bot-123"), Some("123"));
    }
}
