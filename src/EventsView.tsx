import { useRef, useState, type FormEvent } from 'react';
import type { CalendarEvent, InvalidError, Repeat } from './api';
import { formatDay, formatWhen, fromInput, nextFullHour, startOfNextDay, toDateInput, toDateTimeInput } from './dates';
import { EditForm, invalidOf } from './EditForm';
import type { ViewProps } from './useStore';

const REPEAT_LABEL: Record<Repeat, string> = {
  none: 'Once',
  daily: 'Daily',
  weekly: 'Weekly',
  monthly: 'Monthly',
  yearly: 'Yearly',
};

const REMIND_OPTIONS = [
  { minutes: 0, label: 'At start' },
  { minutes: 5, label: '5 minutes before' },
  { minutes: 15, label: '15 minutes before' },
  { minutes: 30, label: '30 minutes before' },
  { minutes: 60, label: '1 hour before' },
  { minutes: 1440, label: '1 day before' },
];

export function upcomingEvents(events: CalendarEvent[]): CalendarEvent[] {
  return events
    .filter((event) => event.nextStart !== null)
    .sort((a, b) => (a.nextStart ?? 0) - (b.nextStart ?? 0) || a.id - b.id);
}

const defaultStart = () => toDateTimeInput(nextFullHour(Date.now()));

export function EventsView(view: ViewProps) {
  const { store } = view;
  const [title, setTitle] = useState('');
  const [start, setStart] = useState(defaultStart);
  const [error, setError] = useState<InvalidError | null>(null);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    const startsAt = fromInput(start);
    if (startsAt === null) return;
    const result = await store.createEvent({
      title,
      notes: '',
      startsAt,
      endsAt: null,
      allDay: false,
      repeat: 'none',
      repeatUntil: null,
      remindMinutes: 15,
    });
    setError(result.ok ? null : invalidOf(result.error));
    if (!result.ok) return;
    setTitle('');
    setStart(defaultStart());
  };

  const upcoming = upcomingEvents(store.events);
  const past = store.events.filter((event) => event.nextStart === null).sort((a, b) => b.startsAt - a.startsAt);

  return (
    <>
      <form className="quick-add" onSubmit={add}>
        <input
          className="input"
          aria-label="New event"
          placeholder="Add an event"
          value={title}
          aria-invalid={error !== null}
          onChange={(event) => {
            setTitle(event.target.value);
            setError(null);
          }}
        />
        <input
          className="input"
          type="datetime-local"
          aria-label="Starts"
          required
          value={start}
          onChange={(event) => setStart(event.target.value)}
        />
        <button type="submit" className="button">
          Add
        </button>
      </form>
      {error !== null && (
        <p className="error" role="alert">
          {error.message}
        </p>
      )}
      {store.loaded && store.events.length === 0 && <p className="empty">No events yet</p>}
      {upcoming.length > 0 && <EventList {...view} events={upcoming} />}
      {past.length > 0 && (
        <section>
          <h2>Past</h2>
          <EventList {...view} events={past} />
        </section>
      )}
    </>
  );
}

export function EventList({ events, ...view }: ViewProps & { events: CalendarEvent[] }) {
  return (
    <ul className="list">
      {events.map((event) => (
        <EventRow key={event.id} {...view} event={event} />
      ))}
    </ul>
  );
}

function repeatLabel(event: CalendarEvent, now: number): string {
  const rule = REPEAT_LABEL[event.repeat];
  return event.repeatUntil === null ? rule : `${rule} until ${formatDay(event.repeatUntil, now)}`;
}

function remindLabel(minutes: number): string {
  const option = REMIND_OPTIONS.find((candidate) => candidate.minutes === minutes);
  return `Remind ${option === undefined ? `${minutes} minutes before` : option.label.toLowerCase()}`;
}

function EventRow({ event, store, now, onDeleted }: ViewProps & { event: CalendarEvent }) {
  const [editing, setEditing] = useState(false);
  const rowButton = useRef<HTMLButtonElement>(null);
  const when = formatWhen(event.nextStart ?? event.startsAt, now, event.allDay);

  const close = () => {
    setEditing(false);
    rowButton.current?.focus();
  };

  return (
    <li className="row" data-state={event.nextStart === null ? 'past' : undefined}>
      <div className="row-head">
        <button
          type="button"
          ref={rowButton}
          className="row-main"
          aria-expanded={editing}
          onClick={() => setEditing(!editing)}
        >
          <span className="row-text">
            <span className="row-title">{event.title}</span>
            <span className="row-meta">
              {when} · {repeatLabel(event, now)} · {remindLabel(event.remindMinutes)}
            </span>
          </span>
        </button>
      </div>
      {editing && <EventForm event={event} store={store} onClose={close} onDeleted={onDeleted} />}
    </li>
  );
}

interface WhenInputProps {
  label: string;
  /** Always in datetime-local format, so turning all-day off brings the time back. */
  value: string;
  allDay: boolean;
  required?: boolean;
  invalid?: boolean;
  onChange: (value: string) => void;
}

function WhenInput({ label, value, allDay, required = false, invalid = false, onChange }: WhenInputProps) {
  return (
    <label className="field">
      {label}
      <input
        className="input"
        type={allDay ? 'date' : 'datetime-local'}
        required={required}
        aria-invalid={invalid}
        value={allDay ? value.slice(0, 10) : value}
        onChange={({ target }) =>
          onChange(allDay && target.value !== '' ? `${target.value}${value.slice(10) || 'T00:00'}` : target.value)
        }
      />
    </label>
  );
}

/** An all-day event starts and ends at local midnight of its days. */
const whenOf = (value: string, allDay: boolean) => fromInput(allDay ? value.slice(0, 10) : value);

function EventForm({
  event,
  store,
  onClose,
  onDeleted,
}: Pick<ViewProps, 'store' | 'onDeleted'> & { event: CalendarEvent; onClose: () => void }) {
  const [title, setTitle] = useState(event.title);
  const [notes, setNotes] = useState(event.notes);
  const [allDay, setAllDay] = useState(event.allDay);
  const [start, setStart] = useState(toDateTimeInput(event.startsAt));
  const [end, setEnd] = useState(event.endsAt === null ? '' : toDateTimeInput(event.endsAt));
  const [repeat, setRepeat] = useState(event.repeat);
  const [until, setUntil] = useState(event.repeatUntil === null ? '' : toDateInput(event.repeatUntil));
  const [remindMinutes, setRemindMinutes] = useState(event.remindMinutes);
  const [error, setError] = useState<InvalidError | null>(null);

  const save = async () => {
    const startsAt = whenOf(start, allDay);
    if (startsAt === null) return;
    const untilDay = fromInput(until);
    const result = await store.updateEvent(event.id, {
      title,
      notes,
      startsAt,
      endsAt: whenOf(end, allDay),
      allDay,
      repeat,
      repeatUntil: untilDay === null ? null : startOfNextDay(untilDay) - 1,
      remindMinutes,
    });
    if (result.ok) onClose();
    else setError(invalidOf(result.error));
  };

  const remove = async () => {
    const result = await store.deleteEvent(event.id);
    if (result.ok) onDeleted(event.title, () => void store.restoreEvent(event.id));
  };

  return (
    <EditForm label={`Edit ${event.title}`} error={error} onSave={save} onCancel={onClose} onDelete={remove}>
      <label className="field">
        Title
        <input
          className="input"
          value={title}
          autoFocus
          aria-invalid={error?.field === 'title'}
          onChange={({ target }) => setTitle(target.value)}
        />
      </label>
      <label className="field">
        Notes
        <textarea className="input" value={notes} onChange={({ target }) => setNotes(target.value)} />
      </label>
      <label className="check">
        <input type="checkbox" checked={allDay} onChange={({ target }) => setAllDay(target.checked)} />
        All day
      </label>
      <div className="fields">
        <WhenInput label="Starts" value={start} allDay={allDay} required onChange={setStart} />
        <WhenInput label="Ends" value={end} allDay={allDay} invalid={error?.field === 'endsAt'} onChange={setEnd} />
      </div>
      <div className="fields">
        <label className="field">
          Repeat
          <select className="input" value={repeat} onChange={({ target }) => setRepeat(target.value as Repeat)}>
            {Object.entries(REPEAT_LABEL).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          Repeat until
          <input
            className="input"
            type="date"
            disabled={repeat === 'none'}
            aria-invalid={error?.field === 'repeatUntil'}
            value={until}
            onChange={({ target }) => setUntil(target.value)}
          />
        </label>
        <label className="field">
          Remind
          <select
            className="input"
            value={remindMinutes}
            aria-invalid={error?.field === 'remindMinutes'}
            onChange={({ target }) => setRemindMinutes(Number(target.value))}
          >
            {REMIND_OPTIONS.map(({ minutes, label }) => (
              <option key={minutes} value={minutes}>
                {label}
              </option>
            ))}
          </select>
        </label>
      </div>
    </EditForm>
  );
}
