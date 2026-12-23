use zeron_doc::{SessionCommandPayload, SessionCommandStatus};
use zeron_proto::WaitingMessage;

use super::{DocHost, EngineError};

impl DocHost {
    pub fn waiting_messages(&self, chat_id: &str) -> Result<Vec<WaitingMessage>, EngineError> {
        let handle = self.open(chat_id)?;
        let pending: Vec<_> = handle
            .doc
            .read_commands()?
            .into_iter()
            .filter(|c| c.status == SessionCommandStatus::Pending)
            .collect();
        if pending.is_empty() {
            return Ok(Vec::new());
        }
        let landed: std::collections::HashSet<String> = handle
            .doc
            .read_entries_shared()
            .unwrap_or_default()
            .iter()
            .map(|entry| entry.id.clone())
            .collect();
        Ok(pending
            .into_iter()
            .filter_map(|c| {
                let (message_id, prompt) = match &c.payload {
                    SessionCommandPayload::Run {
                        request,
                        message_id,
                    } => (Some(message_id.clone()), request.prompt.clone()),
                    SessionCommandPayload::Steer { prompt, message_id } => {
                        (message_id.clone(), prompt.clone())
                    }
                    _ => return None,
                };
                if message_id.as_ref().is_some_and(|id| landed.contains(id)) {
                    return None;
                }
                Some(WaitingMessage {
                    expires_at: Some(c.effective_expiry()),
                    id: c.id,
                    chat_id: chat_id.to_string(),
                    message_id,
                    prompt,
                    issued_by: c.issued_by,
                    sent_at: c.issued_at,
                })
            })
            .collect())
    }

    pub fn watch_waiting_messages(
        &self,
        chat_id: &str,
    ) -> Result<tokio::sync::watch::Receiver<u64>, EngineError> {
        Ok(self.open(chat_id)?.changes.clone())
    }
}
