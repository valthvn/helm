//! Routine times, the clock they are read from, and what a finished reply means.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use chrono::{
    DateTime, Datelike, MappedLocalTime, NaiveDateTime, TimeZone, Utc, Weekday as ChronoWeekday,
};
use zeron_proto::bots::{Outcome, Routine, Weekday, When};

pub const NOTHING_NEW: &str = "(nothing new)";
pub const WAITING_FOR_PERSON: &str = "(waiting for you)";
pub const ROUTINE_HEADER: &str = "[Helm routine]";
pub const HELM_SENDER_NOTE: &str = "This is Helm, not the person. Nobody wrote this message.";

/// The clock a scheduler reads and sleeps against. Tests replace it so they never wait in real time.
pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
    fn sleep_until<'a>(
        &'a self,
        at: DateTime<Utc>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn sleep_until<'a>(
        &'a self,
        at: DateTime<Utc>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            let wait = at
                .signed_duration_since(Utc::now())
                .to_std()
                .unwrap_or(Duration::ZERO);
            tokio::time::sleep(wait).await;
        })
    }
}

fn matches_weekday(wanted: Weekday, actual: ChronoWeekday) -> bool {
    matches!(
        (wanted, actual),
        (Weekday::Mon, ChronoWeekday::Mon)
            | (Weekday::Tue, ChronoWeekday::Tue)
            | (Weekday::Wed, ChronoWeekday::Wed)
            | (Weekday::Thu, ChronoWeekday::Thu)
            | (Weekday::Fri, ChronoWeekday::Fri)
            | (Weekday::Sat, ChronoWeekday::Sat)
            | (Weekday::Sun, ChronoWeekday::Sun)
    )
}

/// The first real instant whose local wall clock is after a time skipped by a spring-forward transition.
fn after_gap<Tz: TimeZone>(timezone: &Tz, target: NaiveDateTime) -> Option<DateTime<Utc>> {
    let mut utc = target - chrono::Duration::days(2);
    for _ in 0..(4 * 24 * 60) {
        let local = timezone.from_utc_datetime(&utc).naive_local();
        if local.date() == target.date() && local.time() > target.time() {
            return Some(utc.and_utc());
        }
        utc += chrono::Duration::minutes(1);
    }
    None
}

/// The next time strictly after `now`.
///
/// A wall time skipped by spring-forward runs at the first valid local instant after the gap. A wall
/// time that happens twice at autumn fall-back runs at its first occurrence only.
pub fn next_time<Tz: TimeZone>(
    when: &When,
    now: DateTime<Utc>,
    timezone: &Tz,
) -> Result<DateTime<Utc>, &'static str> {
    when.validate()?;
    match when {
        When::Every { minutes } => now
            .checked_add_signed(chrono::Duration::minutes(i64::from(*minutes)))
            .ok_or("the next time is out of range"),
        When::Weekly {
            weekdays,
            hour,
            minute,
        } => {
            let local_now = now.with_timezone(timezone).naive_local();
            for days in 0..=7 {
                let date = local_now.date() + chrono::Duration::days(days);
                if !weekdays
                    .iter()
                    .any(|wanted| matches_weekday(*wanted, date.weekday()))
                {
                    continue;
                }
                let Some(naive) = date.and_hms_opt(u32::from(*hour), u32::from(*minute), 0) else {
                    continue;
                };
                let candidate = match timezone.from_local_datetime(&naive) {
                    MappedLocalTime::Single(at) => Some(at.with_timezone(&Utc)),
                    MappedLocalTime::Ambiguous(first, second) => {
                        Some(if first <= second { first } else { second }.with_timezone(&Utc))
                    }
                    MappedLocalTime::None => after_gap(timezone, naive),
                };
                if let Some(candidate) = candidate.filter(|at| *at > now) {
                    return Ok(candidate);
                }
            }
            Err("the next weekly time is out of range")
        }
    }
}

pub fn routine_message(routine: &Routine) -> String {
    format!(
        "{ROUTINE_HEADER}\n\n{HELM_SENDER_NOTE}\n\n<routine id=\"{}\">\n{}\n</routine>",
        routine.id,
        routine.instruction.trim(),
    )
}

fn last_nonempty_line(reply: &str) -> Option<&str> {
    reply
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim_end_matches('\r'))
}

pub fn has_nothing_new_marker(reply: &str) -> bool {
    last_nonempty_line(reply) == Some(NOTHING_NEW)
}

pub fn has_waiting_marker(reply: &str) -> bool {
    last_nonempty_line(reply) == Some(WAITING_FOR_PERSON)
}

pub fn outcome_from_reply(reply: &str) -> Outcome {
    match last_nonempty_line(reply) {
        Some(NOTHING_NEW) => Outcome::NothingNew,
        Some(WAITING_FOR_PERSON) => Outcome::WaitingForPerson,
        _ => Outcome::FoundSomething,
    }
}

pub fn outcome_notifies(outcome: Outcome) -> bool {
    !matches!(outcome, Outcome::NothingNew)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, NaiveDate};

    /// A small DST zone: UTC+1 in winter, UTC+2 from 01:00 UTC on 29 March until 01:00 UTC on
    /// 25 October 2026. This models a spring-forward hour and an autumn repeated hour.
    #[derive(Debug, Clone, Copy)]
    struct TestZone;

    fn offset(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3600).unwrap()
    }

    impl TimeZone for TestZone {
        type Offset = FixedOffset;

        fn from_offset(_: &Self::Offset) -> Self {
            Self
        }

        fn offset_from_local_date(&self, _: &NaiveDate) -> MappedLocalTime<Self::Offset> {
            MappedLocalTime::Single(offset(1))
        }

        fn offset_from_local_datetime(
            &self,
            local: &NaiveDateTime,
        ) -> MappedLocalTime<Self::Offset> {
            let winter = offset(1);
            let summer = offset(2);
            let winter_utc = *local - chrono::Duration::hours(1);
            let summer_utc = *local - chrono::Duration::hours(2);
            let winter_valid = self.offset_from_utc_datetime(&winter_utc) == winter;
            let summer_valid = self.offset_from_utc_datetime(&summer_utc) == summer;
            match (winter_valid, summer_valid) {
                (true, false) => MappedLocalTime::Single(winter),
                (false, true) => MappedLocalTime::Single(summer),
                (true, true) => MappedLocalTime::Ambiguous(winter, summer),
                (false, false) => MappedLocalTime::None,
            }
        }

        fn offset_from_utc_date(&self, _: &NaiveDate) -> Self::Offset {
            offset(1)
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> Self::Offset {
            let spring = NaiveDate::from_ymd_opt(2026, 3, 29)
                .unwrap()
                .and_hms_opt(1, 0, 0)
                .unwrap();
            let autumn = NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(1, 0, 0)
                .unwrap();
            if *utc >= spring && *utc < autumn {
                offset(2)
            } else {
                offset(1)
            }
        }
    }

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn weekly(days: &[Weekday], hour: u8, minute: u8) -> When {
        When::Weekly {
            weekdays: days.to_vec(),
            hour,
            minute,
        }
    }

    #[test]
    fn every_routine_waits_at_least_five_minutes() {
        let now = utc("2026-06-01T12:00:00Z");
        assert_eq!(
            next_time(&When::Every { minutes: 5 }, now, &Utc).unwrap(),
            utc("2026-06-01T12:05:00Z")
        );
        assert!(next_time(&When::Every { minutes: 4 }, now, &Utc).is_err());
        let spring = utc("2026-03-29T00:00:00Z");
        assert_eq!(
            next_time(&When::Every { minutes: 60 }, spring, &TestZone).unwrap(),
            utc("2026-03-29T01:00:00Z")
        );
    }

    #[test]
    fn weekdays_and_midnight_use_the_local_calendar() {
        let plus_two = offset(2);
        // Wednesday 23:30 in UTC+2: the next Friday at local midnight is Thursday 22:00 UTC.
        let now = utc("2026-06-03T21:30:00Z");
        assert_eq!(
            next_time(&weekly(&[Weekday::Fri], 0, 0), now, &plus_two).unwrap(),
            utc("2026-06-04T22:00:00Z")
        );

        // Tuesday afternoon to Monday morning.
        let now = utc("2026-06-02T12:00:00Z");
        assert_eq!(
            next_time(&weekly(&[Weekday::Mon], 9, 15), now, &plus_two).unwrap(),
            utc("2026-06-08T07:15:00Z")
        );
    }

    #[test]
    fn a_time_skipped_by_spring_forward_runs_at_the_first_real_instant_after_it() {
        let now = utc("2026-03-29T00:00:00Z"); // 01:00 local
        let when = weekly(&[Weekday::Sun], 2, 30);
        assert_eq!(
            next_time(&when, now, &TestZone).unwrap(),
            utc("2026-03-29T01:00:00Z")
        ); // 03:00 local
    }

    #[test]
    fn an_hour_repeated_by_fall_back_runs_only_at_its_first_occurrence() {
        let when = weekly(&[Weekday::Sun], 2, 30);
        let before = utc("2026-10-25T00:00:00Z"); // 02:00 local, first pass
        assert_eq!(
            next_time(&when, before, &TestZone).unwrap(),
            utc("2026-10-25T00:30:00Z")
        );

        let between = utc("2026-10-25T00:45:00Z"); // after the first 02:30, before the repeated one
        assert_eq!(
            next_time(&when, between, &TestZone).unwrap(),
            utc("2026-11-01T01:30:00Z")
        );
    }

    #[test]
    fn nothing_new_is_only_the_last_nonempty_line_exactly() {
        assert!(has_nothing_new_marker(
            "Checked all three.\n\n(nothing new)\n"
        ));
        assert!(!has_nothing_new_marker(
            "(nothing new)\nand one new pull request"
        ));
        assert!(!has_nothing_new_marker(" (nothing new)"));
        assert!(!has_nothing_new_marker("(nothing new)."));
        assert_eq!(
            outcome_from_reply("all clear\n(nothing new)"),
            Outcome::NothingNew
        );
        assert_eq!(outcome_from_reply("found it"), Outcome::FoundSomething);
        assert!(!outcome_notifies(Outcome::NothingNew));
        assert!(outcome_notifies(Outcome::FoundSomething));
        assert!(outcome_notifies(Outcome::Failed));
        assert!(outcome_notifies(Outcome::WaitingForPerson));
    }

    #[test]
    fn asking_in_plain_text_is_only_the_last_nonempty_line_exactly() {
        assert!(has_waiting_marker("I need a decision.\n(waiting for you)"));
        assert_eq!(
            outcome_from_reply("I need your decision before I continue.\n\n(waiting for you)\n"),
            Outcome::WaitingForPerson
        );
        assert_eq!(
            outcome_from_reply("(waiting for you)\nThen I found another thing."),
            Outcome::FoundSomething
        );
        assert_eq!(outcome_from_reply(" (waiting for you)"), Outcome::FoundSomething);
        assert_eq!(outcome_from_reply("(waiting for you)."), Outcome::FoundSomething);
    }

    #[test]
    fn routine_messages_say_they_come_from_helm_not_the_person() {
        let routine = Routine {
            id: "r1".into(),
            bot_id: "b1".into(),
            instruction: "Check the inbox".into(),
            when: When::Every { minutes: 5 },
            enabled: true,
            next_at: utc("2026-06-01T12:05:00Z"),
            last_run: None,
        };
        let text = routine_message(&routine);
        assert!(text.starts_with(ROUTINE_HEADER));
        assert!(text.contains(HELM_SENDER_NOTE));
        assert!(text.contains("Check the inbox"));
    }
}
