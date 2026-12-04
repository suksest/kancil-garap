use std::fmt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};

use crate::model::{
    Event, EventFields, EventId, Priority, Recurrence, Repeat, Schedule, Task, TaskFields, TaskId,
    Timestamp,
};

/// Entry `n` moves the schema from version `n` to `n + 1`. Append new entries; never edit old ones.
const MIGRATIONS: &[&str] = &["
CREATE TABLE tasks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    title       TEXT    NOT NULL CHECK (length(trim(title)) > 0),
    notes       TEXT    NOT NULL DEFAULT '',
    due_at      INTEGER,
    priority    TEXT    NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
    done_at     INTEGER,
    deleted_at  INTEGER,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE events (
    id                   INTEGER PRIMARY KEY AUTOINCREMENT,
    title                TEXT    NOT NULL CHECK (length(trim(title)) > 0),
    notes                TEXT    NOT NULL DEFAULT '',
    starts_at            INTEGER NOT NULL,
    ends_at              INTEGER,
    all_day              INTEGER NOT NULL DEFAULT 0 CHECK (all_day IN (0, 1)),
    repeat               TEXT    NOT NULL DEFAULT 'none'
                         CHECK (repeat IN ('none', 'daily', 'weekly', 'monthly', 'yearly')),
    repeat_until         INTEGER,
    remind_minutes       INTEGER NOT NULL DEFAULT 15,
    last_notified_start  INTEGER,
    deleted_at           INTEGER,
    created_at           INTEGER NOT NULL,
    updated_at           INTEGER NOT NULL,
    CHECK (repeat_until IS NULL OR repeat <> 'none')
) STRICT;
"];

const TASK_COLUMNS: &str = "id, title, notes, due_at, priority, done_at, created_at, updated_at";
const EVENT_COLUMNS: &str = "id, title, notes, starts_at, ends_at, all_day, repeat, repeat_until, \
                             remind_minutes, created_at, updated_at";

#[derive(Debug)]
pub enum Error {
    NotFound,
    Sqlite(rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("no such row"),
            Self::Sqlite(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

pub struct Store {
    conn: Connection,
}

pub fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    // Every store call is a single statement or transaction, so a panic cannot leave it half done.
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Store {
    /// Purges soft-deleted rows, so the chance to undo a delete ends when the app restarts.
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        migrate(&mut conn)?;
        conn.execute_batch(
            "DELETE FROM tasks WHERE deleted_at IS NOT NULL;
             DELETE FROM events WHERE deleted_at IS NOT NULL;",
        )?;
        Ok(Self { conn })
    }

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE deleted_at IS NULL ORDER BY id");
        let mut statement = self.conn.prepare(&sql)?;
        let tasks = statement
            .query_map([], task_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(tasks)
    }

    pub fn create_task(&self, fields: &TaskFields, now: Timestamp) -> Result<Task> {
        let sql = format!(
            "INSERT INTO tasks (title, notes, due_at, priority, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             RETURNING {TASK_COLUMNS}"
        );
        let values = params![
            fields.title.as_str(),
            fields.notes,
            fields.due_at,
            fields.priority,
            now
        ];
        Ok(self.conn.query_row(&sql, values, task_from_row)?)
    }

    pub fn update_task(&self, id: TaskId, fields: &TaskFields, now: Timestamp) -> Result<Task> {
        let sql = format!(
            "UPDATE tasks SET title = ?2, notes = ?3, due_at = ?4, priority = ?5, updated_at = ?6
             WHERE id = ?1 AND deleted_at IS NULL
             RETURNING {TASK_COLUMNS}"
        );
        let values = params![
            id,
            fields.title.as_str(),
            fields.notes,
            fields.due_at,
            fields.priority,
            now
        ];
        found(
            self.conn
                .query_row(&sql, values, task_from_row)
                .optional()?,
        )
    }

    /// Marking a done task done again keeps the time it was first marked done.
    pub fn set_task_done(&self, id: TaskId, done: bool, now: Timestamp) -> Result<Task> {
        let sql = format!(
            "UPDATE tasks SET done_at = CASE WHEN ?2 THEN coalesce(done_at, ?3) END, updated_at = ?3
             WHERE id = ?1 AND deleted_at IS NULL
             RETURNING {TASK_COLUMNS}"
        );
        found(
            self.conn
                .query_row(&sql, params![id, done, now], task_from_row)
                .optional()?,
        )
    }

    pub fn delete_task(&self, id: TaskId, now: Timestamp) -> Result<()> {
        self.soft_delete("tasks", id.0, now)
    }

    pub fn restore_task(&self, id: TaskId) -> Result<()> {
        self.restore("tasks", id.0)
    }

    pub fn list_events(&self) -> Result<Vec<Event>> {
        let sql =
            format!("SELECT {EVENT_COLUMNS} FROM events WHERE deleted_at IS NULL ORDER BY id");
        let mut statement = self.conn.prepare(&sql)?;
        let events = statement
            .query_map([], event_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(events)
    }

    pub fn create_event(&self, fields: &EventFields, now: Timestamp) -> Result<Event> {
        let sql = format!(
            "INSERT INTO events (title, notes, starts_at, ends_at, all_day, repeat, repeat_until,
                                 remind_minutes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             RETURNING {EVENT_COLUMNS}"
        );
        let (repeat, until) = fields.schedule.recurrence.parts();
        let values = params![
            fields.title.as_str(),
            fields.notes,
            fields.schedule.start,
            fields.ends_at,
            fields.all_day,
            repeat,
            until,
            fields.remind_minutes,
            now
        ];
        Ok(self.conn.query_row(&sql, values, event_from_row)?)
    }

    pub fn update_event(&self, id: EventId, fields: &EventFields, now: Timestamp) -> Result<Event> {
        let sql = format!(
            "UPDATE events SET title = ?2, notes = ?3, starts_at = ?4, ends_at = ?5, all_day = ?6,
                               repeat = ?7, repeat_until = ?8, remind_minutes = ?9, updated_at = ?10
             WHERE id = ?1 AND deleted_at IS NULL
             RETURNING {EVENT_COLUMNS}"
        );
        let (repeat, until) = fields.schedule.recurrence.parts();
        let values = params![
            id,
            fields.title.as_str(),
            fields.notes,
            fields.schedule.start,
            fields.ends_at,
            fields.all_day,
            repeat,
            until,
            fields.remind_minutes,
            now
        ];
        found(
            self.conn
                .query_row(&sql, values, event_from_row)
                .optional()?,
        )
    }

    pub fn delete_event(&self, id: EventId, now: Timestamp) -> Result<()> {
        self.soft_delete("events", id.0, now)
    }

    pub fn restore_event(&self, id: EventId) -> Result<()> {
        self.restore("events", id.0)
    }

    /// Every live event with the start of the occurrence it was last reminded of.
    pub fn reminder_states(&self) -> Result<Vec<(Event, Option<Timestamp>)>> {
        let sql = format!(
            "SELECT {EVENT_COLUMNS}, last_notified_start FROM events
             WHERE deleted_at IS NULL ORDER BY id"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let states = statement
            .query_map([], |row| {
                Ok((event_from_row(row)?, row.get("last_notified_start")?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(states)
    }

    pub fn mark_notified(&self, id: EventId, start: Timestamp) -> Result<()> {
        let sql = "UPDATE events SET last_notified_start = ?2 WHERE id = ?1";
        changed(self.conn.execute(sql, params![id, start])?)
    }

    /// Deleting a deleted row succeeds and keeps the first deletion time.
    fn soft_delete(&self, table: &str, id: i64, now: Timestamp) -> Result<()> {
        let sql = format!("UPDATE {table} SET deleted_at = coalesce(deleted_at, ?2) WHERE id = ?1");
        changed(self.conn.execute(&sql, params![id, now])?)
    }

    fn restore(&self, table: &str, id: i64) -> Result<()> {
        let sql = format!("UPDATE {table} SET deleted_at = NULL WHERE id = ?1");
        changed(self.conn.execute(&sql, params![id])?)
    }
}

/// Applies the migrations the file has not seen yet, in one transaction, so a crash or a second
/// copy opening the same file at the same time leaves the schema at an old or the new version,
/// never in between.
fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let applied: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (version, sql) in (1_u32..).zip(MIGRATIONS).skip(applied as usize) {
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", version)?;
    }
    transaction.commit()
}

fn found<T>(row: Option<T>) -> Result<T> {
    row.ok_or(Error::NotFound)
}

fn changed(rows: usize) -> Result<()> {
    if rows == 0 {
        Err(Error::NotFound)
    } else {
        Ok(())
    }
}

fn task_from_row(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get("id")?,
        title: row.get("title")?,
        notes: row.get("notes")?,
        due_at: row.get("due_at")?,
        priority: row.get("priority")?,
        done_at: row.get("done_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn event_from_row(row: &Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        id: row.get("id")?,
        title: row.get("title")?,
        notes: row.get("notes")?,
        schedule: Schedule {
            start: row.get("starts_at")?,
            recurrence: Recurrence::new(row.get("repeat")?, row.get("repeat_until")?),
        },
        ends_at: row.get("ends_at")?,
        all_day: row.get("all_day")?,
        remind_minutes: row.get("remind_minutes")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

macro_rules! integer_column {
    ($($name:ident),*) => {$(
        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                self.0.to_sql()
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                i64::column_result(value).map(Self)
            }
        }
    )*};
}

integer_column!(Timestamp, TaskId, EventId);

impl ToSql for Priority {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let text = match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
        };
        Ok(text.into())
    }
}

impl FromSql for Priority {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "low" => Ok(Self::Low),
            "normal" => Ok(Self::Normal),
            "high" => Ok(Self::High),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

impl ToSql for Repeat {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let text = match self {
            Self::None => "none",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        };
        Ok(text.into())
    }
}

impl FromSql for Repeat {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "none" => Ok(Self::None),
            "daily" => Ok(Self::Daily),
            "weekly" => Ok(Self::Weekly),
            "monthly" => Ok(Self::Monthly),
            "yearly" => Ok(Self::Yearly),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::model::{EventInput, Frequency, TaskInput};

    const T0: Timestamp = Timestamp(1_800_000_000_000);

    fn later(minutes: i64) -> Timestamp {
        Timestamp(T0.0 + minutes * 60_000)
    }

    fn open(dir: &TempDir) -> Store {
        Store::open(&dir.path().join("kancil-test.db")).expect("open the store")
    }

    fn task(title: &str) -> TaskFields {
        let input = TaskInput {
            title: title.to_owned(),
            notes: String::new(),
            due_at: None,
            priority: Priority::Normal,
        };
        TaskFields::try_from(input).expect("valid task")
    }

    fn event(title: &str) -> EventFields {
        let input = EventInput {
            title: title.to_owned(),
            notes: String::new(),
            starts_at: later(60),
            ends_at: None,
            all_day: false,
            repeat: Repeat::None,
            repeat_until: None,
            remind_minutes: 15,
        };
        EventFields::try_from(input).expect("valid event")
    }

    fn not_found<T: fmt::Debug>(result: Result<T>) -> bool {
        matches!(result, Err(Error::NotFound))
    }

    #[test]
    fn created_task_is_listed() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let fields = TaskFields {
            notes: "Two litres".to_owned(),
            due_at: Some(later(90)),
            priority: Priority::High,
            ..task("  Buy milk ")
        };

        let created = store.create_task(&fields, T0).unwrap();

        assert_eq!(created.title, "Buy milk");
        assert_eq!(created.notes, "Two litres");
        assert_eq!(created.due_at, Some(later(90)));
        assert_eq!(created.priority, Priority::High);
        assert_eq!(created.done_at, None);
        assert_eq!((created.created_at, created.updated_at), (T0, T0));
        assert_eq!(store.list_tasks().unwrap(), vec![created]);
    }

    #[test]
    fn every_priority_is_stored() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let priorities = [Priority::Low, Priority::Normal, Priority::High];
        for priority in priorities {
            store
                .create_task(
                    &TaskFields {
                        priority,
                        ..task("Task")
                    },
                    T0,
                )
                .unwrap();
        }
        let listed: Vec<_> = store
            .list_tasks()
            .unwrap()
            .iter()
            .map(|task| task.priority)
            .collect();
        assert_eq!(listed, priorities);
    }

    #[test]
    fn update_replaces_the_fields() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let created = store.create_task(&task("Draft"), T0).unwrap();
        let fields = TaskFields {
            notes: "For Monday".to_owned(),
            due_at: Some(later(600)),
            priority: Priority::Low,
            ..task("Final")
        };

        let updated = store.update_task(created.id, &fields, later(5)).unwrap();

        let expected = Task {
            title: "Final".to_owned(),
            notes: "For Monday".to_owned(),
            due_at: Some(later(600)),
            priority: Priority::Low,
            updated_at: later(5),
            ..created
        };
        assert_eq!(updated, expected);
        assert_eq!(store.list_tasks().unwrap(), vec![expected]);
    }

    #[test]
    fn setting_done_twice_keeps_the_first_done_time() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let id = store.create_task(&task("Call the bank"), T0).unwrap().id;

        let first = store.set_task_done(id, true, later(1)).unwrap();
        let second = store.set_task_done(id, true, later(2)).unwrap();

        assert_eq!(first.done_at, Some(later(1)));
        assert_eq!(second.done_at, Some(later(1)));
        let reopened = store.set_task_done(id, false, later(3)).unwrap();
        assert_eq!(reopened.done_at, None);
        assert_eq!(store.list_tasks().unwrap(), vec![reopened]);
    }

    #[test]
    fn deleted_task_is_hidden_until_restored() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let created = store.create_task(&task("Water plants"), T0).unwrap();

        store.delete_task(created.id, later(1)).unwrap();
        assert_eq!(store.list_tasks().unwrap(), vec![]);

        store.restore_task(created.id).unwrap();
        assert_eq!(store.list_tasks().unwrap(), vec![created]);
    }

    #[test]
    fn delete_and_restore_are_safe_to_run_twice() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let created = store.create_task(&task("Water plants"), T0).unwrap();

        store.delete_task(created.id, later(1)).unwrap();
        store.delete_task(created.id, later(2)).unwrap();
        assert_eq!(store.list_tasks().unwrap(), vec![]);

        store.restore_task(created.id).unwrap();
        store.restore_task(created.id).unwrap();
        assert_eq!(store.list_tasks().unwrap(), vec![created]);
    }

    #[test]
    fn missing_or_deleted_tasks_are_not_found() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let missing = TaskId(404);
        assert!(not_found(store.update_task(missing, &task("Nope"), T0)));
        assert!(not_found(store.set_task_done(missing, true, T0)));
        assert!(not_found(store.delete_task(missing, T0)));
        assert!(not_found(store.restore_task(missing)));

        let deleted = store.create_task(&task("Gone"), T0).unwrap().id;
        store.delete_task(deleted, T0).unwrap();
        assert!(not_found(store.update_task(deleted, &task("Edited"), T0)));
        assert!(not_found(store.set_task_done(deleted, true, T0)));
    }

    #[test]
    fn reopening_purges_deleted_rows() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let kept_task = store.create_task(&task("Keep"), T0).unwrap();
        let gone_task = store.create_task(&task("Gone"), T0).unwrap().id;
        let kept_event = store.create_event(&event("Keep"), T0).unwrap();
        let gone_event = store.create_event(&event("Gone"), T0).unwrap().id;
        store.delete_task(gone_task, T0).unwrap();
        store.delete_event(gone_event, T0).unwrap();
        drop(store);

        let store = open(&dir);

        assert_eq!(store.list_tasks().unwrap(), vec![kept_task]);
        assert_eq!(store.list_events().unwrap(), vec![kept_event]);
        assert!(not_found(store.restore_task(gone_task)));
        assert!(not_found(store.restore_event(gone_event)));
    }

    #[test]
    fn opening_the_same_file_twice_keeps_schema_and_rows() {
        let dir = TempDir::new().unwrap();
        let first = open(&dir);
        let created = first.create_task(&task("Survives"), T0).unwrap();

        let second = open(&dir);
        assert_eq!(second.list_tasks().unwrap(), vec![created.clone()]);
        drop((first, second));

        let third = open(&dir);
        let added = third.create_task(&task("Added later"), T0).unwrap();
        assert_eq!(third.list_tasks().unwrap(), vec![created, added]);
    }

    #[test]
    fn created_event_is_listed() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let fields = EventFields {
            notes: "Room 4".to_owned(),
            schedule: Schedule {
                start: later(60),
                recurrence: Recurrence::Repeats {
                    every: Frequency::Weekly,
                    until: Some(later(60 * 24 * 28)),
                },
            },
            ends_at: Some(later(90)),
            all_day: true,
            remind_minutes: 30,
            ..event("Review")
        };

        let created = store.create_event(&fields, T0).unwrap();

        assert_eq!(created.title, "Review");
        assert_eq!(created.notes, "Room 4");
        assert_eq!(created.schedule, fields.schedule);
        assert_eq!(created.ends_at, Some(later(90)));
        assert!(created.all_day);
        assert_eq!(created.remind_minutes, 30);
        assert_eq!((created.created_at, created.updated_at), (T0, T0));
        assert_eq!(store.list_events().unwrap(), vec![created]);
    }

    #[test]
    fn every_repeat_is_stored() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let start = later(60);
        let rules = [
            Recurrence::Once,
            Recurrence::Repeats {
                every: Frequency::Daily,
                until: None,
            },
            Recurrence::Repeats {
                every: Frequency::Weekly,
                until: Some(later(120)),
            },
            Recurrence::Repeats {
                every: Frequency::Monthly,
                until: None,
            },
            Recurrence::Repeats {
                every: Frequency::Yearly,
                until: Some(start),
            },
        ];
        for recurrence in rules {
            store
                .create_event(
                    &EventFields {
                        schedule: Schedule { start, recurrence },
                        ..event("E")
                    },
                    T0,
                )
                .unwrap();
        }
        let listed: Vec<_> = store
            .list_events()
            .unwrap()
            .iter()
            .map(|event| event.schedule.recurrence)
            .collect();
        assert_eq!(listed, rules);
    }

    #[test]
    fn event_update_delete_and_restore() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let created = store.create_event(&event("Dentist"), T0).unwrap();
        let fields = EventFields {
            schedule: Schedule {
                start: later(120),
                recurrence: Recurrence::Repeats {
                    every: Frequency::Yearly,
                    until: None,
                },
            },
            remind_minutes: 1440,
            ..event("Dentist, moved")
        };

        let updated = store.update_event(created.id, &fields, later(5)).unwrap();
        let expected = Event {
            title: "Dentist, moved".to_owned(),
            schedule: fields.schedule,
            remind_minutes: 1440,
            updated_at: later(5),
            ..created
        };
        assert_eq!(updated, expected);

        store.delete_event(created.id, later(6)).unwrap();
        store.delete_event(created.id, later(7)).unwrap();
        assert_eq!(store.list_events().unwrap(), vec![]);
        assert!(not_found(store.update_event(created.id, &fields, later(8))));

        store.restore_event(created.id).unwrap();
        store.restore_event(created.id).unwrap();
        assert_eq!(store.list_events().unwrap(), vec![expected]);
    }

    #[test]
    fn reminder_states_follow_marks_and_deletes() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let kept = store.create_event(&event("Standup"), T0).unwrap();
        let gone = store.create_event(&event("Cancelled"), T0).unwrap();
        assert_eq!(
            store.reminder_states().unwrap(),
            vec![(kept.clone(), None), (gone.clone(), None)]
        );

        store.mark_notified(kept.id, later(60)).unwrap();
        store.mark_notified(kept.id, later(60)).unwrap();
        store.delete_event(gone.id, later(1)).unwrap();

        assert_eq!(
            store.reminder_states().unwrap(),
            vec![(kept, Some(later(60)))]
        );
        assert!(not_found(store.mark_notified(EventId(404), later(60))));
    }

    #[test]
    fn missing_events_are_not_found() {
        let dir = TempDir::new().unwrap();
        let store = open(&dir);
        let missing = EventId(404);
        assert!(not_found(store.update_event(missing, &event("Nope"), T0)));
        assert!(not_found(store.delete_event(missing, T0)));
        assert!(not_found(store.restore_event(missing)));
    }
}
