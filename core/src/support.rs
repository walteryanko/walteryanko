//! Support exports are allowlisted technical facts, never project/log dumps.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SupportEvent {
    pub at: Option<u64>,
    pub category: String,
    pub code: String,
}
pub fn sanitized_events(log: &str) -> Vec<SupportEvent> {
    log.lines()
        .rev()
        .take(200)
        .filter_map(|line| {
            let (prefix, _message) = line.split_once("] ")?;
            let (at, category) = prefix.split_once(" [")?;
            if ![
                "Audio",
                "AI",
                "Project",
                "Plan",
                "Export",
                "Error",
                "Separation",
                "Master",
                "FullAuto",
            ]
            .contains(&category)
            {
                return None;
            }
            Some(SupportEvent {
                at: at.parse().ok(),
                category: category.into(),
                code: if category == "Error" {
                    "operation_failed"
                } else {
                    "event_recorded"
                }
                .into(),
            })
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn support_never_copies_secrets_prompts_or_paths() {
        let log="123 [AI] sk-secret user@example.com C:\\Users\\Private\\song.wav prompt=PRIVATE\n124 [Error] /home/private/work\n125 [Unknown] token";
        let s = serde_json::to_string(&sanitized_events(log)).unwrap();
        for secret in ["sk-secret", "PRIVATE", "Users", "user@", "/home", "token"] {
            assert!(!s.contains(secret));
        }
        assert_eq!(sanitized_events(log).len(), 2);
    }
}
