use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::Local;
use serde::Serialize;
use tauri::State;

use crate::model::{
    Event, EventFields, EventId, EventInput, Invalid, Task, TaskFields, TaskId, TaskInput,
    Timestamp,
};
use crate::recurrence::{next_start_from, start_of_day};
use crate::store::{self, Store};

type Db<'a> = State<'a, Mutex<Store>>;

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CommandError {
    Invalid {
        field: &'static str,
        message: String,
    },
    NotFound,
    Storage {
        message: String,
    },
}

impl From<Invalid> for CommandError {
    fn from(invalid: Invalid) -> Self {
        Self::Invalid {
            field: invalid.field(),
            message: invalid.message(),
        }
    }
}

impl From<store::Error> for CommandError {
    fn from(error: store::Error) -> Self {
        match error {
            store::Error::NotFound => Self::NotFound,
            store::Error::Sqlite(error) => Self::Storage {
                message: error.to_string(),
            },
        }
    }
}

type Response<T> = Result<T, CommandError>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    #[serde(flatten)]
    event: Event,
    next_start: Option<Timestamp>,
}

impl EventView {
    fn new(event: Event, today: Timestamp) -> Self {
        let next_start = next_start_from(&event.schedule, today, &Local);
        Self { event, next_start }
    }
}

fn today() -> Timestamp {
    start_of_day(&Local::now())
}

fn lock<'a>(db: &'a Db<'_>) -> MutexGuard<'a, Store> {
    // Every store call is a single statement or transaction, so a panic cannot leave it half done.
    db.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
pub fn task_list(db: Db<'_>) -> Response<Vec<Task>> {
    Ok(lock(&db).list_tasks()?)
}

#[tauri::command]
pub fn task_create(db: Db<'_>, input: TaskInput) -> Response<Task> {
    let fields = TaskFields::try_from(input)?;
    Ok(lock(&db).create_task(&fields, Timestamp::now())?)
}

#[tauri::command]
pub fn task_update(db: Db<'_>, id: TaskId, input: TaskInput) -> Response<Task> {
    let fields = TaskFields::try_from(input)?;
    Ok(lock(&db).update_task(id, &fields, Timestamp::now())?)
}

#[tauri::command]
pub fn task_set_done(db: Db<'_>, id: TaskId, done: bool) -> Response<Task> {
    Ok(lock(&db).set_task_done(id, done, Timestamp::now())?)
}

#[tauri::command]
pub fn task_delete(db: Db<'_>, id: TaskId) -> Response<()> {
    Ok(lock(&db).delete_task(id, Timestamp::now())?)
}

#[tauri::command]
pub fn task_restore(db: Db<'_>, id: TaskId) -> Response<()> {
    Ok(lock(&db).restore_task(id)?)
}

#[tauri::command]
pub fn event_list(db: Db<'_>) -> Response<Vec<EventView>> {
    let events = lock(&db).list_events()?;
    let today = today();
    Ok(events
        .into_iter()
        .map(|event| EventView::new(event, today))
        .collect())
}

#[tauri::command]
pub fn event_create(db: Db<'_>, input: EventInput) -> Response<EventView> {
    let fields = EventFields::try_from(input)?;
    let event = lock(&db).create_event(&fields, Timestamp::now())?;
    Ok(EventView::new(event, today()))
}

#[tauri::command]
pub fn event_update(db: Db<'_>, id: EventId, input: EventInput) -> Response<EventView> {
    let fields = EventFields::try_from(input)?;
    let event = lock(&db).update_event(id, &fields, Timestamp::now())?;
    Ok(EventView::new(event, today()))
}

#[tauri::command]
pub fn event_delete(db: Db<'_>, id: EventId) -> Response<()> {
    Ok(lock(&db).delete_event(id, Timestamp::now())?)
}

#[tauri::command]
pub fn event_restore(db: Db<'_>, id: EventId) -> Response<()> {
    Ok(lock(&db).restore_event(id)?)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::{Frequency, Recurrence, Schedule};

    #[test]
    fn errors_reach_the_ui_as_tagged_objects() {
        let invalid = serde_json::to_value(CommandError::from(Invalid::EndsBeforeStart)).unwrap();
        assert_eq!(invalid["kind"], "invalid");
        assert_eq!(invalid["field"], "endsAt");
        assert!(invalid["message"].is_string());

        let missing = serde_json::to_value(CommandError::from(store::Error::NotFound)).unwrap();
        assert_eq!(missing, json!({ "kind": "notFound" }));
    }

    #[test]
    fn events_reach_the_ui_flat_and_camel_case() {
        let event = Event {
            id: EventId(7),
            title: "Rent".to_owned(),
            notes: String::new(),
            schedule: Schedule {
                start: Timestamp(1_000),
                recurrence: Recurrence::Repeats {
                    every: Frequency::Monthly,
                    until: Some(Timestamp(9_000)),
                },
            },
            ends_at: None,
            all_day: true,
            remind_minutes: 60,
            created_at: Timestamp(1),
            updated_at: Timestamp(2),
        };
        let view = EventView {
            event,
            next_start: Some(Timestamp(5_000)),
        };

        assert_eq!(
            serde_json::to_value(view).unwrap(),
            json!({
                "id": 7,
                "title": "Rent",
                "notes": "",
                "startsAt": 1_000,
                "repeat": "monthly",
                "repeatUntil": 9_000,
                "endsAt": null,
                "allDay": true,
                "remindMinutes": 60,
                "createdAt": 1,
                "updatedAt": 2,
                "nextStart": 5_000,
            })
        );
    }
}
