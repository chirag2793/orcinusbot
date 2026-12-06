use chrono::{Duration, Utc};
use orcinus_agent::{
    AdmissionDecision, HostUsage, IdleAction, LayeredIdleController, ResourceCaps, admit_workload,
};

#[test]
fn layered_idle_timers_advance_and_reset_on_fake_clock() {
    let t0 = Utc::now();
    let mut ctrl = LayeredIdleController::new(t0, 60, 300, 900, 3600);

    assert_eq!(ctrl.poll(t0), IdleAction::Active);
    assert_eq!(ctrl.poll(t0 + Duration::seconds(59)), IdleAction::Active);
    assert_eq!(ctrl.poll(t0 + Duration::seconds(60)), IdleAction::DimUi);
    assert_eq!(
        ctrl.poll(t0 + Duration::seconds(300)),
        IdleAction::SuspendTabs
    );
    assert_eq!(
        ctrl.poll(t0 + Duration::seconds(900)),
        IdleAction::PauseSandbox
    );
    assert_eq!(
        ctrl.poll(t0 + Duration::seconds(3600)),
        IdleAction::Hibernate
    );

    // Activity resets layered timer cleanly
    let t1 = t0 + Duration::seconds(3700);
    ctrl.record_activity(t1);
    assert_eq!(ctrl.poll(t1), IdleAction::Active);
    assert_eq!(ctrl.poll(t1 + Duration::seconds(120)), IdleAction::DimUi);
}

#[test]
fn browser_tab_and_host_admission_caps_are_enforced() {
    let caps = ResourceCaps {
        max_sandboxes_per_host: 16,
        max_browsers_per_sandbox: 2,
        max_tabs_per_browser: 8,
        max_concurrent_runs_per_org: 4,
    };

    assert_eq!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 15,
                sandbox_browsers: 1,
                browser_tabs: 7,
                org_running_runs: 3,
            }
        ),
        AdmissionDecision::Allow
    );

    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 16,
                sandbox_browsers: 1,
                browser_tabs: 1,
                org_running_runs: 1,
            }
        ),
        AdmissionDecision::Reject(_)
    ));

    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 1,
                sandbox_browsers: 2,
                browser_tabs: 1,
                org_running_runs: 1,
            }
        ),
        AdmissionDecision::Reject(_)
    ));

    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 1,
                sandbox_browsers: 1,
                browser_tabs: 8,
                org_running_runs: 1,
            }
        ),
        AdmissionDecision::Reject(_)
    ));

    assert!(matches!(
        admit_workload(
            &caps,
            &HostUsage {
                active_sandboxes: 1,
                sandbox_browsers: 1,
                browser_tabs: 1,
                org_running_runs: 4,
            }
        ),
        AdmissionDecision::Reject(_)
    ));
}
