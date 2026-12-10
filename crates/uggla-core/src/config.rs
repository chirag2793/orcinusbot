use serde::{Deserialize, Serialize};

/// Runtime edition passed as data into shared application builders.
///
/// Edition differences sit behind trait implementations selected in binary `main`
/// rather than conditional compilation in domain crates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Hosted,
    Local,
}

impl Edition {
    #[must_use]
    pub const fn is_hosted(self) -> bool {
        matches!(self, Self::Hosted)
    }

    #[must_use]
    pub const fn is_local(self) -> bool {
        matches!(self, Self::Local)
    }
}
