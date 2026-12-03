use chrono::{
    DateTime, Days, LocalResult, Months, NaiveDateTime, NaiveTime, Offset, TimeDelta, TimeZone,
};

use crate::model::{Frequency, Recurrence, Schedule, Timestamp};

const DAY_MS: i64 = 86_400_000;

/// The start of the first occurrence at or after `from`, or `None` when no occurrence is left.
///
/// Occurrence `n` is the first local start plus `n` days, weeks, months or years, counted from the
/// first start so that a month-end date clamps in short months and comes back afterwards.
pub fn next_start_from<Tz: TimeZone>(
    schedule: &Schedule,
    from: Timestamp,
    tz: &Tz,
) -> Option<Timestamp> {
    let Recurrence::Repeats { every, until } = schedule.recurrence else {
        return (schedule.start >= from).then_some(schedule.start);
    };
    let first = tz
        .timestamp_millis_opt(schedule.start.0)
        .single()?
        .naive_local();
    // Every occurrence before this index starts before `from`, even with a whole day of offset
    // change in between, so the scan starts a few steps from the answer instead of at zero.
    let behind = from
        .0
        .saturating_sub(schedule.start.0)
        .saturating_sub(3 * DAY_MS)
        .max(0);
    let mut n = u32::try_from(behind / longest_step_ms(every)).ok()?;
    loop {
        let start = occurrence(first, every, n, tz)?;
        if until.is_some_and(|until| start > until) {
            return None;
        }
        if start >= from {
            return Some(start);
        }
        n = n.checked_add(1)?;
    }
}

pub fn start_of_day<Tz: TimeZone>(now: &DateTime<Tz>) -> Timestamp {
    let midnight = now.date_naive().and_time(NaiveTime::MIN);
    Timestamp(localize(&now.timezone(), midnight).timestamp_millis())
}

fn longest_step_ms(every: Frequency) -> i64 {
    let days = match every {
        Frequency::Daily => 1,
        Frequency::Weekly => 7,
        Frequency::Monthly => 31,
        Frequency::Yearly => 366,
    };
    days * DAY_MS
}

fn occurrence<Tz: TimeZone>(
    first: NaiveDateTime,
    every: Frequency,
    n: u32,
    tz: &Tz,
) -> Option<Timestamp> {
    let local = match every {
        Frequency::Daily => first.checked_add_days(Days::new(n.into())),
        Frequency::Weekly => first.checked_add_days(Days::new(u64::from(n) * 7)),
        Frequency::Monthly => first.checked_add_months(Months::new(n)),
        Frequency::Yearly => first.checked_add_months(Months::new(n.checked_mul(12)?)),
    }?;
    Some(Timestamp(localize(tz, local).timestamp_millis()))
}

/// Resolves a wall-clock time the way RFC 5545 does: a repeated time takes its first instant, and a
/// time skipped by a spring-forward gap is read with the offset in force before the gap, which
/// moves it forward by the length of the gap.
fn localize<Tz: TimeZone>(tz: &Tz, local: NaiveDateTime) -> DateTime<Tz> {
    match tz.from_local_datetime(&local) {
        LocalResult::Single(time) | LocalResult::Ambiguous(time, _) => time,
        LocalResult::None => {
            let before = tz
                .offset_from_utc_datetime(&(local - TimeDelta::days(1)))
                .fix();
            tz.from_utc_datetime(&(local - before))
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, NaiveDate, Utc};

    use super::*;

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Timestamp {
        let time = Utc
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .unwrap();
        Timestamp(time.timestamp_millis())
    }

    fn once(start: Timestamp) -> Schedule {
        Schedule {
            start,
            recurrence: Recurrence::Once,
        }
    }

    fn every(every: Frequency, start: Timestamp) -> Schedule {
        Schedule {
            start,
            recurrence: Recurrence::Repeats { every, until: None },
        }
    }

    fn until(every: Frequency, start: Timestamp, until: Timestamp) -> Schedule {
        Schedule {
            start,
            recurrence: Recurrence::Repeats {
                every,
                until: Some(until),
            },
        }
    }

    #[test]
    fn next_start_in_utc() {
        use Frequency::{Daily, Monthly, Weekly, Yearly};
        #[rustfmt::skip]
        let cases = [
            ("once, still ahead", once(utc(2026, 12, 10, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 10, 9, 0))),
            ("once, at from", once(utc(2026, 12, 3, 9, 0)), utc(2026, 12, 3, 9, 0), Some(utc(2026, 12, 3, 9, 0))),
            ("once, already past", once(utc(2026, 12, 1, 9, 0)), utc(2026, 12, 3, 0, 0), None),
            ("daily, first start ahead", every(Daily, utc(2026, 12, 10, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 10, 9, 0))),
            ("daily, later today", every(Daily, utc(2026, 12, 1, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 3, 9, 0))),
            ("daily, today's has started", every(Daily, utc(2026, 12, 1, 9, 0)), utc(2026, 12, 3, 9, 1), Some(utc(2026, 12, 4, 9, 0))),
            ("daily, ten years on", every(Daily, utc(2016, 12, 1, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 3, 9, 0))),
            ("weekly", every(Weekly, utc(2026, 12, 1, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 8, 9, 0))),
            ("weekly, on the day", every(Weekly, utc(2026, 12, 1, 9, 0)), utc(2026, 12, 8, 0, 0), Some(utc(2026, 12, 8, 9, 0))),
            ("monthly 31st, February clamps", every(Monthly, utc(2027, 1, 31, 9, 0)), utc(2027, 2, 1, 0, 0), Some(utc(2027, 2, 28, 9, 0))),
            ("monthly 31st, back after February", every(Monthly, utc(2027, 1, 31, 9, 0)), utc(2027, 3, 1, 0, 0), Some(utc(2027, 3, 31, 9, 0))),
            ("monthly 31st, April clamps", every(Monthly, utc(2027, 1, 31, 9, 0)), utc(2027, 4, 1, 0, 0), Some(utc(2027, 4, 30, 9, 0))),
            ("monthly 31st, leap February", every(Monthly, utc(2027, 1, 31, 9, 0)), utc(2028, 2, 1, 0, 0), Some(utc(2028, 2, 29, 9, 0))),
            ("monthly 31st, years on", every(Monthly, utc(2027, 1, 31, 9, 0)), utc(2036, 7, 1, 0, 0), Some(utc(2036, 7, 31, 9, 0))),
            ("yearly 29 February, common year", every(Yearly, utc(2028, 2, 29, 9, 0)), utc(2028, 3, 1, 0, 0), Some(utc(2029, 2, 28, 9, 0))),
            ("yearly 29 February, next leap year", every(Yearly, utc(2028, 2, 29, 9, 0)), utc(2031, 3, 1, 0, 0), Some(utc(2032, 2, 29, 9, 0))),
            ("until, last one counts", until(Daily, utc(2026, 12, 1, 9, 0), utc(2026, 12, 3, 9, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 3, 9, 0))),
            ("until, after the last one", until(Daily, utc(2026, 12, 1, 9, 0), utc(2026, 12, 3, 9, 0)), utc(2026, 12, 3, 9, 1), None),
            ("until, ends before from", until(Weekly, utc(2026, 11, 1, 9, 0), utc(2026, 12, 2, 23, 59)), utc(2026, 12, 3, 0, 0), None),
            ("until, between occurrences", until(Monthly, utc(2026, 10, 15, 9, 0), utc(2026, 12, 20, 0, 0)), utc(2026, 12, 3, 0, 0), Some(utc(2026, 12, 15, 9, 0))),
        ];
        for (name, schedule, from, expected) in cases {
            assert_eq!(next_start_from(&schedule, from, &Utc), expected, "{name}");
        }
    }

    #[test]
    fn next_start_keeps_the_wall_clock_in_a_fixed_offset() {
        let jakarta = FixedOffset::east_opt(7 * 3600).unwrap();
        // 31 January 09:00 in UTC+7 is 02:00 UTC.
        let schedule = every(Frequency::Monthly, utc(2027, 1, 31, 2, 0));
        let next = next_start_from(&schedule, utc(2027, 2, 1, 0, 0), &jakarta);
        assert_eq!(next, Some(utc(2027, 2, 28, 2, 0)));
    }

    /// A Central European zone pinned to 2026: UTC+1, and UTC+2 from 29 March 01:00 UTC to 25
    /// October 01:00 UTC. Local 02:00 to 03:00 on 29 March never happens, and local 02:00 to 03:00
    /// on 25 October happens twice.
    #[derive(Debug, Clone, Copy)]
    struct TestZone;

    impl TestZone {
        fn offset_at(instant: &NaiveDateTime) -> FixedOffset {
            let summer = utc(2026, 3, 29, 1, 0)..utc(2026, 10, 25, 1, 0);
            let at = Timestamp(instant.and_utc().timestamp_millis());
            let hours = if summer.contains(&at) { 2 } else { 1 };
            FixedOffset::east_opt(hours * 3600).unwrap()
        }
    }

    impl TimeZone for TestZone {
        type Offset = FixedOffset;

        fn from_offset(_: &FixedOffset) -> Self {
            TestZone
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
            self.offset_from_local_datetime(&local.and_time(NaiveTime::MIN))
        }

        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
            let mut fits = [1, 2]
                .map(|hours| FixedOffset::east_opt(hours * 3600).unwrap())
                .into_iter()
                .filter(|offset| Self::offset_at(&(*local - *offset)) == *offset);
            match (fits.next(), fits.next()) {
                (None, _) => LocalResult::None,
                (Some(offset), None) => LocalResult::Single(offset),
                (Some(standard), Some(summer)) => LocalResult::Ambiguous(summer, standard),
            }
        }

        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            Self::offset_at(&utc.and_time(NaiveTime::MIN))
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            Self::offset_at(utc)
        }
    }

    #[test]
    fn next_start_across_daylight_saving() {
        use Frequency::{Daily, Weekly};
        #[rustfmt::skip]
        let cases = [
            // 09:00 local is 08:00 UTC in winter and 07:00 UTC in summer.
            ("daily across spring forward", every(Daily, utc(2026, 3, 27, 8, 0)), utc(2026, 3, 29, 22, 0), Some(utc(2026, 3, 30, 7, 0))),
            ("weekly across fall back", every(Weekly, utc(2026, 10, 20, 7, 0)), utc(2026, 10, 25, 23, 0), Some(utc(2026, 10, 27, 8, 0))),
            ("weekly, summer to winter, months on", every(Weekly, utc(2026, 6, 2, 7, 0)), utc(2026, 12, 2, 23, 0), Some(utc(2026, 12, 8, 8, 0))),
            // 02:30 local does not exist on 29 March, so that day's occurrence is 03:30 local.
            ("daily inside the spring gap", every(Daily, utc(2026, 3, 28, 1, 30)), utc(2026, 3, 28, 23, 0), Some(utc(2026, 3, 29, 1, 30))),
            ("daily after the spring gap", every(Daily, utc(2026, 3, 28, 1, 30)), utc(2026, 3, 29, 22, 0), Some(utc(2026, 3, 30, 0, 30))),
            // 02:30 local happens twice on 25 October; the first one counts.
            ("daily inside the autumn overlap", every(Daily, utc(2026, 10, 24, 0, 30)), utc(2026, 10, 24, 22, 0), Some(utc(2026, 10, 25, 0, 30))),
        ];
        for (name, schedule, from, expected) in cases {
            assert_eq!(
                next_start_from(&schedule, from, &TestZone),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn start_of_day_in_a_zone() {
        let afternoon = TestZone.from_utc_datetime(&utc_naive(2026, 7, 1, 13, 0));
        assert_eq!(start_of_day(&afternoon), utc(2026, 6, 30, 22, 0));
        let early_winter_morning = TestZone.from_utc_datetime(&utc_naive(2026, 12, 2, 23, 30));
        assert_eq!(start_of_day(&early_winter_morning), utc(2026, 12, 2, 23, 0));
    }

    fn utc_naive(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
            .unwrap()
            .naive_utc()
    }
}
