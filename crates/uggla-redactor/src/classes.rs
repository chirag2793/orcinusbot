use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveClass {
    Names,
    Emails,
    Phones,
    Ids,
    Secrets,
    Paths,
}

impl SensitiveClass {
    #[must_use]
    pub const fn placeholder(self) -> &'static str {
        match self {
            Self::Names => "[REDACTED:NAME]",
            Self::Emails => "[REDACTED:EMAIL]",
            Self::Phones => "[REDACTED:PHONE]",
            Self::Ids => "[REDACTED:ID]",
            Self::Secrets => "[REDACTED:SECRET]",
            Self::Paths => "[REDACTED:PATH]",
        }
    }
}
