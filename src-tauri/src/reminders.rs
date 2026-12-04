use std::fmt::Display;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use chrono::{Local, NaiveDateTime, TimeZone};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::model::{Event, EventId, Timestamp};
use crate::recurrence::next_start_from;
use crate::store::{self, Store, lock};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
// How long a missed reminder (laptop asleep, app not running) is still worth sending for a timed
// event without an end.
const LATE_REMINDER_MS: i64 = 60 * MINUTE_MS;
const TICK: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub event: EventId,
    pub start: Timestamp,
    pub title: String,
    pub body: String,
}

/// The start of the occurrence to announce at `now`, or `None`.
///
/// An occurrence's window opens `remind_minutes` before its start and closes at its end. A lead
/// time longer than the repeat period leaves several windows open at once, and the latest wins.
pub fn due_reminder<Tz: TimeZone>(
    event: &Event,
    last_notified: Option<Timestamp>,
    now: Timestamp,
    tz: &Tz,
) -> Option<Timestamp> {
    // A window contains `now` exactly when its start is in (now - length, now + lead].
    let latest_open = Timestamp(now.0 + i64::from(event.remind_minutes) * MINUTE_MS);
    let mut from = Timestamp(now.0 - length_ms(event) + 1);
    let mut latest = None;
    while let Some(start) =
        next_start_from(&event.schedule, from, tz).filter(|start| *start <= latest_open)
    {
        latest = Some(start);
        from = Timestamp(start.0 + 1);
    }
    // Not-equal rather than later-than, so an event moved earlier is announced again.
    latest.filter(|start| Some(*start) != last_notified)
}

fn length_ms(event: &Event) -> i64 {
    match event.ends_at {
        // An end at the start would give a reminder at the start an empty window.
        Some(end) if end > event.schedule.start => end.0 - event.schedule.start.0,
        _ if event.all_day => DAY_MS,
        _ => LATE_REMINDER_MS,
    }
}

/// The notification text for the occurrence at `start`, in 24-hour local time.
pub fn body<Tz: TimeZone>(
    all_day: bool,
    start: Timestamp,
    now: Timestamp,
    tz: &Tz,
) -> Option<String> {
    let started = start <= now;
    let start = local(start, tz)?;
    let today = start.date() == local(now, tz)?.date();
    let day = start.format("%a %-d %b");
    let time = start.format("%H:%M");
    Some(match (all_day, started, today) {
        (true, _, true) => "All day today".to_owned(),
        (true, _, false) => format!("All day on {day}"),
        (false, true, _) => format!("Started at {time}"),
        (false, false, true) => format!("Starts at {time}"),
        (false, false, false) => format!("Starts {day} at {time}"),
    })
}

fn local<Tz: TimeZone>(at: Timestamp, tz: &Tz) -> Option<NaiveDateTime> {
    Some(tz.timestamp_millis_opt(at.0).single()?.naive_local())
}

fn due_reminders<Tz: TimeZone>(
    store: &Store,
    now: Timestamp,
    tz: &Tz,
) -> store::Result<Vec<Reminder>> {
    let reminders = store
        .reminder_states()?
        .into_iter()
        .filter_map(|(event, last_notified)| {
            let start = due_reminder(&event, last_notified, now, tz)?;
            Some(Reminder {
                event: event.id,
                start,
                body: body(event.all_day, start, now, tz)?,
                title: event.title,
            })
        })
        .collect();
    Ok(reminders)
}

/// Sends every reminder due at `now` and records each one that was sent.
pub fn tick<Tz: TimeZone, E: Display>(
    store: &Mutex<Store>,
    now: Timestamp,
    tz: &Tz,
    mut send: impl FnMut(&Reminder) -> Result<(), E>,
) {
    // The lock is released before sending, so a slow notification never holds up a command.
    let due = due_reminders(&lock(store), now, tz);
    let due = match due {
        Ok(due) => due,
        Err(error) => {
            eprintln!("kancil: could not read events for reminders: {error}");
            return;
        }
    };
    for reminder in due {
        // Sending before marking means a crash in between repeats a reminder instead of losing it.
        if let Err(error) = send(&reminder) {
            eprintln!("kancil: could not show a reminder: {error}");
            continue;
        }
        if let Err(error) = lock(store).mark_notified(reminder.event, reminder.start) {
            eprintln!("kancil: could not record a sent reminder: {error}");
        }
    }
}

pub fn spawn(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let store = app.state::<Mutex<Store>>();
        loop {
            tick(&store, Timestamp::now(), &Local, |reminder| {
                app.notification()
                    .builder()
                    .title(&reminder.title)
                    .body(&reminder.body)
                    .show()
            });
            thread::sleep(TICK);
        }
    });
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, Utc};
    use tempfile::TempDir;

    use super::*;
    use crate::model::{EventFields, EventInput, Frequency, Recurrence, Repeat, Schedule};

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Timestamp {
        let time = Utc
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .unwrap();
        Timestamp(time.timestamp_millis())
    }

    /// A one-off timed event with no end and the default 15-minute reminder.
    fn once(start: Timestamp) -> Event {
        Event {
            id: EventId(1),
            title: "Dentist".to_owned(),
            notes: String::new(),
            schedule: Schedule {
                start,
                recurrence: Recurrence::Once,
            },
            ends_at: None,
            all_day: false,
            remind_minutes: 15,
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        }
    }

    fn repeats(every: Frequency, start: Timestamp, until: Option<Timestamp>) -> Event {
        Event {
            schedule: Schedule {
                start,
                recurrence: Recurrence::Repeats { every, until },
            },
            ..once(start)
        }
    }

    #[test]
    fn due_reminder_rules() {
        let ten = utc(2026, 12, 4, 10, 0);
        let dentist = once(ten);
        let meeting = Event {
            ends_at: Some(utc(2026, 12, 4, 11, 0)),
            ..once(ten)
        };
        let holiday = Event {
            all_day: true,
            ..once(utc(2026, 12, 5, 0, 0))
        };
        let weekly = repeats(Frequency::Weekly, utc(2026, 11, 27, 9, 0), None);
        let daily_day_ahead = Event {
            remind_minutes: 1440,
            ..repeats(Frequency::Daily, utc(2026, 12, 1, 9, 0), None)
        };
        let daily_until = repeats(
            Frequency::Daily,
            utc(2026, 12, 1, 9, 0),
            Some(utc(2026, 12, 3, 9, 0)),
        );
        let instant = Event {
            ends_at: Some(ten),
            remind_minutes: 0,
            ..once(ten)
        };
        #[rustfmt::skip]
        let cases = [
            ("before the window", &dentist, None, utc(2026, 12, 4, 9, 44), None),
            ("at the window opening", &dentist, None, utc(2026, 12, 4, 9, 45), Some(ten)),
            ("already notified", &dentist, Some(ten), utc(2026, 12, 4, 9, 50), None),
            ("started, not ended", &meeting, None, utc(2026, 12, 4, 10, 30), Some(ten)),
            ("ended", &meeting, None, utc(2026, 12, 4, 11, 0), None),
            ("no end, inside the hour", &dentist, None, utc(2026, 12, 4, 10, 59), Some(ten)),
            ("no end, an hour after the start", &dentist, None, utc(2026, 12, 4, 11, 0), None),
            ("all day, during the day", &holiday, None, utc(2026, 12, 5, 18, 0), Some(utc(2026, 12, 5, 0, 0))),
            ("all day, the next day", &holiday, None, utc(2026, 12, 6, 0, 0), None),
            ("weekly, last week's notified", &weekly, Some(utc(2026, 11, 27, 9, 0)), utc(2026, 12, 4, 8, 50), Some(utc(2026, 12, 4, 9, 0))),
            ("daily, day ahead, two windows open", &daily_day_ahead, Some(utc(2026, 12, 4, 9, 0)), utc(2026, 12, 4, 9, 30), Some(utc(2026, 12, 5, 9, 0))),
            ("daily, day ahead, the later one notified", &daily_day_ahead, Some(utc(2026, 12, 5, 9, 0)), utc(2026, 12, 4, 9, 30), None),
            ("moved earlier than the one notified", &dentist, Some(utc(2026, 12, 4, 11, 0)), utc(2026, 12, 4, 9, 50), Some(ten)),
            ("last day before repeat until", &daily_until, None, utc(2026, 12, 3, 8, 50), Some(utc(2026, 12, 3, 9, 0))),
            ("past repeat until", &daily_until, None, utc(2026, 12, 4, 8, 50), None),
            ("ends at its start, reminded at the start", &instant, None, utc(2026, 12, 4, 10, 1), Some(ten)),
        ];
        for (name, event, last_notified, now, expected) in cases {
            assert_eq!(
                due_reminder(event, last_notified, now, &Utc),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn body_text() {
        let utc_zone = FixedOffset::east_opt(0).unwrap();
        let jakarta = FixedOffset::east_opt(7 * 3600).unwrap();
        // Both are 21:45 on Thursday 4 December 2025, local time.
        let now = utc(2025, 12, 4, 21, 45);
        let jakarta_now = utc(2025, 12, 4, 14, 45);
        #[rustfmt::skip]
        let cases = [
            ("later today", utc_zone, false, utc(2025, 12, 4, 22, 0), now, "Starts at 22:00"),
            ("another day", utc_zone, false, utc(2025, 12, 5, 9, 0), now, "Starts Fri 5 Dec at 09:00"),
            ("started", utc_zone, false, utc(2025, 12, 4, 21, 30), now, "Started at 21:30"),
            ("all day today", utc_zone, true, utc(2025, 12, 4, 0, 0), now, "All day today"),
            ("all day on another day", utc_zone, true, utc(2025, 12, 5, 0, 0), now, "All day on Fri 5 Dec"),
            // In Jakarta 16:00 UTC is 23:00 on Thursday and 17:30 UTC is 00:30 on Friday.
            ("local time, same local day", jakarta, false, utc(2025, 12, 4, 16, 0), jakarta_now, "Starts at 23:00"),
            ("local time, past local midnight", jakarta, false, utc(2025, 12, 4, 17, 30), jakarta_now, "Starts Fri 5 Dec at 00:30"),
        ];
        for (name, tz, all_day, start, now, expected) in cases {
            assert_eq!(
                body(all_day, start, now, &tz).as_deref(),
                Some(expected),
                "{name}"
            );
        }
    }

    /// A store holding one daily 22:00 UTC event with a 15-minute reminder, from 4 December 2026.
    fn store_with_daily_event(dir: &TempDir) -> (Mutex<Store>, EventId) {
        let store = Store::open(&dir.path().join("kancil-test.db")).unwrap();
        let input = EventInput {
            title: "Take medicine".to_owned(),
            notes: String::new(),
            starts_at: utc(2026, 12, 4, 22, 0),
            ends_at: None,
            all_day: false,
            repeat: Repeat::Daily,
            repeat_until: None,
            remind_minutes: 15,
        };
        let fields = EventFields::try_from(input).unwrap();
        let id = store
            .create_event(&fields, utc(2026, 12, 1, 0, 0))
            .unwrap()
            .id;
        (Mutex::new(store), id)
    }

    fn reopen(dir: &TempDir) -> Mutex<Store> {
        Mutex::new(Store::open(&dir.path().join("kancil-test.db")).unwrap())
    }

    fn record(sent: &mut Vec<Reminder>) -> impl FnMut(&Reminder) -> Result<(), &'static str> + '_ {
        |reminder| {
            sent.push(reminder.clone());
            Ok(())
        }
    }

    fn medicine(event: EventId, day: u32) -> Reminder {
        Reminder {
            event,
            start: utc(2026, 12, day, 22, 0),
            title: "Take medicine".to_owned(),
            body: "Starts at 22:00".to_owned(),
        }
    }

    #[test]
    fn tick_sends_a_reminder_once() {
        let dir = TempDir::new().unwrap();
        let (store, id) = store_with_daily_event(&dir);
        let mut sent = Vec::new();

        tick(&store, utc(2026, 12, 4, 21, 50), &Utc, record(&mut sent));
        tick(&store, utc(2026, 12, 4, 21, 51), &Utc, record(&mut sent));

        assert_eq!(sent, vec![medicine(id, 4)]);
    }

    #[test]
    fn tick_retries_a_failed_send() {
        let dir = TempDir::new().unwrap();
        let (store, id) = store_with_daily_event(&dir);
        let mut attempts = Vec::new();
        let mut sent = Vec::new();

        tick(&store, utc(2026, 12, 4, 21, 50), &Utc, |reminder| {
            attempts.push(reminder.clone());
            Err("no notification server")
        });
        tick(&store, utc(2026, 12, 4, 21, 51), &Utc, record(&mut sent));
        tick(&store, utc(2026, 12, 4, 21, 52), &Utc, record(&mut sent));

        assert_eq!(attempts, vec![medicine(id, 4)]);
        assert_eq!(sent, vec![medicine(id, 4)]);
    }

    #[test]
    fn tick_after_reopening_does_not_repeat() {
        let dir = TempDir::new().unwrap();
        let (store, id) = store_with_daily_event(&dir);
        let mut before = Vec::new();
        tick(&store, utc(2026, 12, 4, 21, 50), &Utc, record(&mut before));
        drop(store);

        let store = reopen(&dir);
        let mut after = Vec::new();
        tick(&store, utc(2026, 12, 4, 21, 51), &Utc, record(&mut after));
        assert_eq!(after, vec![]);

        tick(&store, utc(2026, 12, 5, 21, 50), &Utc, record(&mut after));
        assert_eq!(before, vec![medicine(id, 4)]);
        assert_eq!(after, vec![medicine(id, 5)]);
    }
}
