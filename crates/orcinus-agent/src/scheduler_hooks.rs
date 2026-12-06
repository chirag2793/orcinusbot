#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleCheckInput {
    pub idle_secs: u64,
    pub ui_idle_threshold_secs: u64,
    pub tab_idle_threshold_secs: u64,
    pub pause_threshold_secs: u64,
    pub hibernate_threshold_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleAction {
    Active,
    DimUi,
    SuspendTabs,
    PauseSandbox,
    Hibernate,
}

#[must_use]
pub const fn evaluate_idle_policy(input: IdleCheckInput) -> IdleAction {
    if input.idle_secs >= input.hibernate_threshold_secs {
        IdleAction::Hibernate
    } else if input.idle_secs >= input.pause_threshold_secs {
        IdleAction::PauseSandbox
    } else if input.idle_secs >= input.tab_idle_threshold_secs {
        IdleAction::SuspendTabs
    } else if input.idle_secs >= input.ui_idle_threshold_secs {
        IdleAction::DimUi
    } else {
        IdleAction::Active
    }
}
