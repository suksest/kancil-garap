use chrono::Utc;
use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};

pub const TITLE_MAX_CHARS: usize = 200;
pub const REMIND_MAX_MINUTES: u16 = 40_320;

/// UTC epoch milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub fn now() -> Self {
        Self(Utc::now().timestamp_millis())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Normal,
    High,
}

/// The repeat rule as the UI sends it and the `repeat` column stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    None,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recurrence {
    Once,
    Repeats {
        every: Frequency,
        until: Option<Timestamp>,
    },
}

impl Recurrence {
    /// Builds the rule from its two stored or sent halves. An end date without a repeat is dropped.
    pub fn new(repeat: Repeat, until: Option<Timestamp>) -> Self {
        let every = match repeat {
            Repeat::None => return Self::Once,
            Repeat::Daily => Frequency::Daily,
            Repeat::Weekly => Frequency::Weekly,
            Repeat::Monthly => Frequency::Monthly,
            Repeat::Yearly => Frequency::Yearly,
        };
        Self::Repeats { every, until }
    }

    pub fn parts(self) -> (Repeat, Option<Timestamp>) {
        let Self::Repeats { every, until } = self else {
            return (Repeat::None, None);
        };
        let repeat = match every {
            Frequency::Daily => Repeat::Daily,
            Frequency::Weekly => Repeat::Weekly,
            Frequency::Monthly => Repeat::Monthly,
            Frequency::Yearly => Repeat::Yearly,
        };
        (repeat, until)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    pub start: Timestamp,
    pub recurrence: Recurrence,
}

impl Serialize for Schedule {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (repeat, until) = self.recurrence.parts();
        let mut fields = serializer.serialize_struct("Schedule", 3)?;
        fields.serialize_field("startsAt", &self.start)?;
        fields.serialize_field("repeat", &repeat)?;
        fields.serialize_field("repeatUntil", &until)?;
        fields.end()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: TaskId,
    pub title: String,
    pub notes: String,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
    pub done_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: EventId,
    pub title: String,
    pub notes: String,
    #[serde(flatten)]
    pub schedule: Schedule,
    pub ends_at: Option<Timestamp>,
    pub all_day: bool,
    pub remind_minutes: u16,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    pub title: String,
    pub notes: String,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventInput {
    pub title: String,
    pub notes: String,
    pub starts_at: Timestamp,
    pub ends_at: Option<Timestamp>,
    pub all_day: bool,
    pub repeat: Repeat,
    pub repeat_until: Option<Timestamp>,
    pub remind_minutes: i64,
}

/// One broken validation rule. The UI branches on `field`; tests branch on the variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    TitleEmpty,
    TitleTooLong,
    EndsBeforeStart,
    RepeatUntilBeforeStart,
    RemindOutOfRange,
}

impl Invalid {
    pub fn field(self) -> &'static str {
        match self {
            Self::TitleEmpty | Self::TitleTooLong => "title",
            Self::EndsBeforeStart => "endsAt",
            Self::RepeatUntilBeforeStart => "repeatUntil",
            Self::RemindOutOfRange => "remindMinutes",
        }
    }

    pub fn message(self) -> String {
        match self {
            Self::TitleEmpty => "Enter a title.".to_owned(),
            Self::TitleTooLong => {
                format!("Keep the title to {TITLE_MAX_CHARS} characters or fewer.")
            }
            Self::EndsBeforeStart => "The end cannot be before the start.".to_owned(),
            Self::RepeatUntilBeforeStart => "Repeat until cannot be before the start.".to_owned(),
            Self::RemindOutOfRange => {
                format!("Remind before must be between 0 and {REMIND_MAX_MINUTES} minutes.")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

impl Title {
    pub fn parse(raw: &str) -> Result<Self, Invalid> {
        let title = raw.trim();
        if title.is_empty() {
            return Err(Invalid::TitleEmpty);
        }
        if title.chars().count() > TITLE_MAX_CHARS {
            return Err(Invalid::TitleTooLong);
        }
        Ok(Self(title.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFields {
    pub title: Title,
    pub notes: String,
    pub due_at: Option<Timestamp>,
    pub priority: Priority,
}

impl TryFrom<TaskInput> for TaskFields {
    type Error = Invalid;

    fn try_from(input: TaskInput) -> Result<Self, Invalid> {
        Ok(Self {
            title: Title::parse(&input.title)?,
            notes: input.notes,
            due_at: input.due_at,
            priority: input.priority,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventFields {
    pub title: Title,
    pub notes: String,
    pub schedule: Schedule,
    pub ends_at: Option<Timestamp>,
    pub all_day: bool,
    pub remind_minutes: u16,
}

impl TryFrom<EventInput> for EventFields {
    type Error = Invalid;

    fn try_from(input: EventInput) -> Result<Self, Invalid> {
        let title = Title::parse(&input.title)?;
        let start = input.starts_at;
        if input.ends_at.is_some_and(|end| end < start) {
            return Err(Invalid::EndsBeforeStart);
        }
        let recurrence = Recurrence::new(input.repeat, input.repeat_until);
        if let Recurrence::Repeats {
            until: Some(until), ..
        } = recurrence
            && until < start
        {
            return Err(Invalid::RepeatUntilBeforeStart);
        }
        let remind_minutes = u16::try_from(input.remind_minutes)
            .ok()
            .filter(|minutes| *minutes <= REMIND_MAX_MINUTES)
            .ok_or(Invalid::RemindOutOfRange)?;
        Ok(Self {
            title,
            notes: input.notes,
            schedule: Schedule { start, recurrence },
            ends_at: input.ends_at,
            all_day: input.all_day,
            remind_minutes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Timestamp = Timestamp(1_800_000_000_000);

    fn task(title: &str) -> TaskInput {
        TaskInput {
            title: title.to_owned(),
            notes: String::new(),
            due_at: None,
            priority: Priority::Normal,
        }
    }

    fn event() -> EventInput {
        EventInput {
            title: "Standup".to_owned(),
            notes: String::new(),
            starts_at: START,
            ends_at: None,
            all_day: false,
            repeat: Repeat::None,
            repeat_until: None,
            remind_minutes: 15,
        }
    }

    fn minutes_later(minutes: i64) -> Option<Timestamp> {
        Some(Timestamp(START.0 + minutes * 60_000))
    }

    #[test]
    fn task_title_rules() {
        let cases = [
            (
                "trimmed",
                "  Buy milk \n".to_owned(),
                Ok("Buy milk".to_owned()),
            ),
            ("empty", String::new(), Err(Invalid::TitleEmpty)),
            (
                "only whitespace",
                " \t\n ".to_owned(),
                Err(Invalid::TitleEmpty),
            ),
            ("200 characters", "a".repeat(200), Ok("a".repeat(200))),
            (
                "201 characters",
                "a".repeat(201),
                Err(Invalid::TitleTooLong),
            ),
            (
                "counts characters, not bytes",
                "é".repeat(200),
                Ok("é".repeat(200)),
            ),
        ];
        for (name, title, expected) in cases {
            let parsed = TaskFields::try_from(task(&title));
            let title = parsed.map(|fields| fields.title.as_str().to_owned());
            assert_eq!(title, expected, "{name}");
        }
    }

    #[test]
    fn event_title_is_validated_like_a_task_title() {
        let input = EventInput {
            title: "   ".to_owned(),
            ..event()
        };
        assert_eq!(EventFields::try_from(input), Err(Invalid::TitleEmpty));
    }

    #[test]
    fn event_rules() {
        let cases: [(&str, EventInput, Option<Invalid>); 11] = [
            ("defaults", event(), None),
            (
                "ends after start",
                EventInput {
                    ends_at: minutes_later(30),
                    ..event()
                },
                None,
            ),
            (
                "ends at start",
                EventInput {
                    ends_at: minutes_later(0),
                    ..event()
                },
                None,
            ),
            (
                "ends before start",
                EventInput {
                    ends_at: minutes_later(-1),
                    ..event()
                },
                Some(Invalid::EndsBeforeStart),
            ),
            (
                "repeat until after start",
                EventInput {
                    repeat: Repeat::Daily,
                    repeat_until: minutes_later(1),
                    ..event()
                },
                None,
            ),
            (
                "repeat until before start",
                EventInput {
                    repeat: Repeat::Weekly,
                    repeat_until: minutes_later(-1),
                    ..event()
                },
                Some(Invalid::RepeatUntilBeforeStart),
            ),
            (
                "repeat until without a repeat is ignored",
                EventInput {
                    repeat_until: minutes_later(-1),
                    ..event()
                },
                None,
            ),
            (
                "remind at start",
                EventInput {
                    remind_minutes: 0,
                    ..event()
                },
                None,
            ),
            (
                "remind 28 days before",
                EventInput {
                    remind_minutes: 40_320,
                    ..event()
                },
                None,
            ),
            (
                "remind after start",
                EventInput {
                    remind_minutes: -1,
                    ..event()
                },
                Some(Invalid::RemindOutOfRange),
            ),
            (
                "remind more than 28 days before",
                EventInput {
                    remind_minutes: 40_321,
                    ..event()
                },
                Some(Invalid::RemindOutOfRange),
            ),
        ];
        for (name, input, expected) in cases {
            assert_eq!(EventFields::try_from(input).err(), expected, "{name}");
        }
    }

    #[test]
    fn repeat_until_is_dropped_without_a_repeat() {
        let input = EventInput {
            repeat_until: minutes_later(60),
            ..event()
        };
        let fields = EventFields::try_from(input).expect("valid input");
        assert_eq!(fields.schedule.recurrence, Recurrence::Once);
    }
}
