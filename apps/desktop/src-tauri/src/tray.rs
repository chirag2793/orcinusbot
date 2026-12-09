#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrayStatus {
    #[default]
    Idle,
    Running,
    Listening,
    PausedByPolicy,
    UpdatePending,
}

#[derive(Debug, Clone, Default)]
pub struct TrayController {
    status: TrayStatus,
}

impl TrayController {
    #[must_use]
    pub const fn status(&self) -> TrayStatus {
        self.status
    }

    pub fn set_status(&mut self, next: TrayStatus) {
        self.status = next;
    }

    #[must_use]
    pub const fn tooltip(&self) -> &'static str {
        match self.status {
            TrayStatus::Idle => "Orcinus: Idle",
            TrayStatus::Running => "Orcinus: Local server running",
            TrayStatus::Listening => "Orcinus: Dictation active",
            TrayStatus::PausedByPolicy => "Orcinus: Restricted by Enterprise Policy Lock",
            TrayStatus::UpdatePending => "Orcinus: Verified update ready to restart",
        }
    }
}
