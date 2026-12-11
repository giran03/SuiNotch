//! Quick notes / scratchpad persisted in `notes.json`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub text: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Notes {
    #[serde(default = "default_next_id")]
    pub next_id: u64,
    #[serde(default)]
    pub items: Vec<Note>,
}

fn default_next_id() -> u64 {
    1
}

impl Notes {
    pub fn add(&mut self, text: &str, now: i64) -> Option<u64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.insert(0, Note { id, text: trimmed.to_string(), updated_at: now });
        if self.items.len() > 24 {
            self.items.truncate(24);
        }
        Some(id)
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        self.items.len() != before
    }

    pub fn update(&mut self, id: u64, text: &str, now: i64) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(n) = self.items.iter_mut().find(|n| n.id == id) {
            n.text = trimmed.to_string();
            n.updated_at = now;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_add_and_delete() {
        let mut n = Notes::default();
        assert!(n.add("   ", 10).is_none());
        let id = n.add("Buy milk", 10).unwrap();
        assert_eq!(n.items.len(), 1);
        assert!(n.update(id, "Buy oat milk", 20));
        assert_eq!(n.items[0].text, "Buy oat milk");
        assert!(!n.update(id, "   ", 30));
        assert!(n.delete(id));
        assert!(n.items.is_empty());
    }
}
