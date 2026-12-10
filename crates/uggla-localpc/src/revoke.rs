use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use tokio_util::sync::CancellationToken;

/// Immediate kill switch for Local-PC grants and in-flight filesystem operations (`SC-003`).
///
/// Calling [`KillSwitch::revoke`] sets the atomic flag and cancels the associated token,
/// aborting any in-flight chunked writes and rejecting subsequent calls immediately (<< 1 s).
#[derive(Clone, Debug)]
pub struct KillSwitch {
    revoked: Arc<AtomicBool>,
    token: CancellationToken,
}

impl Default for KillSwitch {
    fn default() -> Self {
        Self::new()
    }
}

impl KillSwitch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            revoked: Arc::new(AtomicBool::new(false)),
            token: CancellationToken::new(),
        }
    }

    #[must_use]
    pub fn is_revoked(&self) -> bool {
        self.revoked.load(Ordering::SeqCst) || self.token.is_cancelled()
    }

    /// Triggers immediate revocation and returns the monotonic instant of revocation.
    pub fn revoke(&self) -> Instant {
        self.revoked.store(true, Ordering::SeqCst);
        self.token.cancel();
        Instant::now()
    }

    #[must_use]
    pub fn child_token(&self) -> CancellationToken {
        self.token.child_token()
    }
}
