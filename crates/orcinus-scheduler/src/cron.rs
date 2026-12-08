use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use croner::Cron;
use croner::parser::CronParser;
use jiff::Timestamp;
use jiff::civil::DateTime as CivilDateTime;
use jiff::tz::{AmbiguousOffset, TimeZone as IanaTz};

use crate::error::SchedulerError;

/// Cron schedule evaluated in an explicit IANA timezone (`R2`).
///
/// DST rules:
/// - Skipped local times (spring-forward gap) fire once at the transition's next valid instant.
/// - Repeated local times (fall-back fold) fire once on the first occurrence only.
#[derive(Debug, Clone)]
pub struct CronSchedule {
    expr: String,
    tz_name: String,
    cron: Cron,
    tz: IanaTz,
}

impl CronSchedule {
    pub fn parse(expr: &str, tz_name: &str) -> Result<Self, SchedulerError> {
        let trimmed = expr.trim();
        let cron = CronParser::builder()
            .build()
            .parse(trimmed)
            .map_err(|e| SchedulerError::InvalidCron(e.to_string()))?;
        let tz = jiff::tz::db()
            .get(tz_name.trim())
            .map_err(|e| SchedulerError::InvalidTimezone(format!("{tz_name}: {e}")))?;
        Ok(Self {
            expr: trimmed.to_string(),
            tz_name: tz_name.trim().to_string(),
            cron,
            tz,
        })
    }

    #[must_use]
    pub fn expr(&self) -> &str {
        &self.expr
    }

    #[must_use]
    pub fn tz_name(&self) -> &str {
        &self.tz_name
    }

    /// Computes the next UTC instant strictly after `after` obeying R2 DST rules.
    pub fn next_due(&self, after: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, SchedulerError> {
        let after_ts = Timestamp::new(after.timestamp(), after.timestamp_subsec_nanos() as i32)
            .map_err(|e| SchedulerError::InvalidConfig(e.to_string()))?;
        let zoned_after = after_ts.to_zoned(self.tz.clone());
        let civil_after = zoned_after.datetime();

        // Start probing from 2 hours before current local wall time (clamped) so any
        // active spring-forward gap or fall-back first-fold candidate isn't missed.
        let approx_after_utc = civil_to_chrono_utc(civil_after)?;
        let mut probe_utc = approx_after_utc - chrono::Duration::hours(2);

        for _ in 0..4096 {
            let candidate = match self.cron.find_next_occurrence(&probe_utc, false) {
                Ok(c) => c,
                Err(_) => return Ok(None),
            };
            let civil = chrono_utc_to_civil(candidate)?;
            if let Some(resolved_ts) = resolve_local_dst(&self.tz, civil)? {
                let resolved_utc = timestamp_to_chrono_utc(resolved_ts);
                if resolved_utc > after {
                    return Ok(Some(resolved_utc));
                }
            }
            probe_utc = candidate;
        }
        Ok(None)
    }
}

fn resolve_local_dst(tz: &IanaTz, dt: CivilDateTime) -> Result<Option<Timestamp>, SchedulerError> {
    let amb = tz.to_ambiguous_timestamp(dt);
    match amb.offset() {
        AmbiguousOffset::Unambiguous { offset } => offset
            .to_timestamp(dt)
            .map(Some)
            .map_err(|e| SchedulerError::InvalidConfig(e.to_string())),
        AmbiguousOffset::Fold { before, .. } => {
            // Fall-back repeated local time fires ONCE on the earlier (first) occurrence.
            before
                .to_timestamp(dt)
                .map(Some)
                .map_err(|e| SchedulerError::InvalidConfig(e.to_string()))
        }
        AmbiguousOffset::Gap { after, .. } => {
            // In a spring-forward gap `[start, end)`, using the *after* offset places `dt`
            // strictly before the transition instant, so `tz.following(...)` yields the exact
            // next valid instant at which clocks become valid again (`R2`).
            let before_transition = after
                .to_timestamp(dt)
                .map_err(|e| SchedulerError::InvalidConfig(e.to_string()))?;
            if let Some(tr) = tz.following(before_transition).next() {
                Ok(Some(tr.timestamp()))
            } else {
                Ok(Some(before_transition))
            }
        }
    }
}

fn civil_to_chrono_utc(c: CivilDateTime) -> Result<DateTime<Utc>, SchedulerError> {
    let date = NaiveDate::from_ymd_opt(c.year() as i32, c.month() as u32, c.day() as u32)
        .ok_or_else(|| SchedulerError::InvalidConfig("invalid civil date".into()))?;
    let time = NaiveTime::from_hms_opt(c.hour() as u32, c.minute() as u32, c.second() as u32)
        .ok_or_else(|| SchedulerError::InvalidConfig("invalid civil time".into()))?;
    Ok(Utc.from_utc_datetime(&NaiveDateTime::new(date, time)))
}

fn chrono_utc_to_civil(dt: DateTime<Utc>) -> Result<CivilDateTime, SchedulerError> {
    CivilDateTime::new(
        dt.year() as i16,
        dt.month() as i8,
        dt.day() as i8,
        dt.hour() as i8,
        dt.minute() as i8,
        dt.second() as i8,
        0,
    )
    .map_err(|e| SchedulerError::InvalidConfig(e.to_string()))
}

fn timestamp_to_chrono_utc(ts: Timestamp) -> DateTime<Utc> {
    Utc.timestamp_opt(ts.as_second(), 0)
        .single()
        .unwrap_or_else(Utc::now)
}
