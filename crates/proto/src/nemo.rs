//! Nemo's conversation: the orchestrator's own chat, which starts tasks and never edits code.

use serde::{Deserialize, Serialize};

use crate::{HarnessId, ReasoningLevel};

pub const CHAT_PREFIX: &str = "nemo-";
pub const CHAT_TITLE: &str = "Nemo";

/// Set by the engine on Nemo's runs: the agent is started with Helm's tools and none of its own.
pub const ORCHESTRATOR_ENV: &str = "HELM_ADE_ORCHESTRATOR";

pub fn is_nemo_chat(chat_id: &str) -> bool {
    chat_id.starts_with(CHAT_PREFIX)
}

/// Nemo's conversation, a Bot's conversation, or a voice session: none is a task, and what they start is.
pub fn is_lead_chat(chat_id: &str) -> bool {
    is_nemo_chat(chat_id) || crate::bots::is_bot_chat(chat_id) || crate::voice::is_orchestrator_chat(chat_id)
}

/// The agents that can be Nemo's brain.
pub fn can_be_brain(harness: HarnessId) -> bool {
    matches!(harness, HarnessId::ClaudeCode | HarnessId::Codex)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brain {
    pub harness: HarnessId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<ReasoningLevel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrainSettings {
    /// What the person chose; none leaves it to Helm.
    pub chosen: Option<Brain>,
    /// What the next conversation runs on; none when no agent that can be Nemo's brain is ready.
    pub next: Option<Brain>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NemoChat {
    pub chat_id: String,
    pub brain: Option<Brain>,
}

/// Begins the id a command gets when it wasn't carried out but put to the person.
pub const ASKED_PREFIX: &str = "asked:";

/// What Nemo can't do without the person's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Asking {
    /// Merge a task's work into its project.
    Keep,
    Discard,
    Push,
    /// Have one more agent at work than Nemo may on its own.
    Start,
    /// Change a task's model on its own agent.
    Model,
    /// The rest are about a task the person started and didn't name in their request.
    Message,
    Answer,
    Stop,
    Rename,
    /// Delete a Bot.
    DeleteBot,
    /// Run a Routine more often than every 30 minutes.
    FrequentRoutine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    pub what: Asking,
    /// The task's or Bot's id, or for a push the project's.
    pub target: String,
    pub title: String,
    /// The change or words that would be used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub asked_at: chrono::DateTime<chrono::Utc>,
}

/// What can be put before the person in the right panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Showing {
    Preview,
    File,
    Changes,
    /// A page Nemo wrote.
    Page,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub what: Showing,
    /// The task it is about; none for a page.
    pub task: Option<String>,
    pub title: String,
    pub url: Option<String>,
    /// In the task's folder.
    pub path: Option<String>,
    pub line: Option<u32>,
    /// It is Nemo's own page, or about a task Nemo started.
    pub by_nemo: bool,
    /// Shown because the task finished, not because Nemo was asked to.
    pub finished: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nemos_chat_is_told_from_a_task() {
        assert!(is_nemo_chat("nemo-1f"));
        assert!(!is_nemo_chat("9f1c2a3b-nemo-1"));
        assert!(is_lead_chat("nemo-1f"));
        assert!(is_lead_chat("bot-1f"));
        assert!(!is_nemo_chat("bot-1f"));
        assert!(is_lead_chat(&format!("{}1", crate::voice::ORCHESTRATOR_CHAT_PREFIX)));
        assert!(!is_lead_chat("9f1c2a3b"));
        assert!(can_be_brain(HarnessId::Codex));
        assert!(!can_be_brain(HarnessId::Opencode));
    }
}
