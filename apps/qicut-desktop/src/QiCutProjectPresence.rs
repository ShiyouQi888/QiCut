//! Desktop lifecycle for project-folder editor presence.

use std::path::Path;

use qicut_core::{QiCutProjectPresenceParticipant, QiCutProjectPresenceSession};

#[derive(Default)]
pub(super) struct QiCutDesktopProjectPresence {
    session: Option<QiCutProjectPresenceSession>,
    pub(super) participants: Vec<QiCutProjectPresenceParticipant>,
}

impl QiCutDesktopProjectPresence {
    pub(super) fn join(manifest_path: &Path, project_id: &str) -> Self {
        let raw_name = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "QiCut Editor".to_owned());
        let display_name = raw_name
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|character| !character.is_control())
            .take(48)
            .collect::<String>();
        let display_name = if display_name.trim().is_empty() {
            "QiCut Editor"
        } else {
            display_name.trim()
        };
        let Ok(mut session) =
            QiCutProjectPresenceSession::join(manifest_path, project_id, display_name)
        else {
            return Self::default();
        };
        let Ok(participants) = session.heartbeat() else {
            return Self::default();
        };
        Self {
            session: Some(session),
            participants,
        }
    }

    pub(super) fn refresh(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let Ok(participants) = session.heartbeat() else {
            return false;
        };
        if self.participants == participants {
            return false;
        }
        self.participants = participants;
        true
    }

    pub(super) fn summary(&self) -> Option<String> {
        if self.participants.is_empty() {
            return None;
        }
        let names = self
            .participants
            .iter()
            .map(|participant| participant.display_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!(
            "Active editors in this shared project folder ({}): {names}",
            self.participants.len()
        ))
    }
}
