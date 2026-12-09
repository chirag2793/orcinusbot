#![no_main]
use chrono::Utc;
use libfuzzer_sys::fuzz_target;
use orcinus_scheduler::cron::CronSchedule;

fuzz_target!(|data: &[u8]| {
    if let Ok(expr) = std::str::from_utf8(data) {
        if let Ok(sched) = CronSchedule::parse(expr, "America/New_York") {
            let _ = sched.next_due(Utc::now());
        }
    }
});
