use chrono::{Duration, TimeZone, Utc};
use orcinus_scheduler::cron::CronSchedule;
use proptest::prelude::*;

const TZS: [&str; 4] = ["UTC", "America/New_York", "Europe/Berlin", "Asia/Kolkata"];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn cron_next_due_is_strictly_monotonic_and_respects_timezone_dst(
        minute in 0u32..60,
        hour in 0u32..24,
        tz_idx in 0usize..4,
        day_offset in 0i64..400,
        sec_offset in 0i64..86_400,
    ) {
        let expr = format!("{minute} {hour} * * *");
        let tz = TZS[tz_idx];
        let sched = CronSchedule::parse(&expr, tz).unwrap();
        let start = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
            + Duration::days(day_offset)
            + Duration::seconds(sec_offset);

        let d1 = sched.next_due(start).unwrap().expect("first due");
        prop_assert!(d1 > start);
        let d2 = sched.next_due(d1).unwrap().expect("second due");
        prop_assert!(d2 > d1);

        // Two consecutive daily occurrences are at most 26h apart (even across 1h DST transitions)
        // and at least 22h apart.
        let delta_secs = (d2 - d1).num_seconds();
        prop_assert!((79_200..=93_600).contains(&delta_secs));
    }
}
