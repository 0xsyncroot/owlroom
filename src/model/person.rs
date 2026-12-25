use serde::{Deserialize, Serialize};

/// What somebody is called where they work with others.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    /// What they do, such as "BA".
    #[serde(default)]
    pub role: String,
    /// Stands for them beside the name. Without one their initials do.
    #[serde(default)]
    pub emoji: String,
}

impl Person {
    pub fn new(name: impl Into<String>, role: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            role: role.into(),
            emoji: String::new(),
        }
    }

    pub fn with_emoji(mut self, emoji: impl Into<String>) -> Self {
        self.emoji = emoji.into();
        self
    }
}
