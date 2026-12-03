import { useRef, useState, type FormEvent } from 'react';
import type { InvalidError, Priority, Task } from './api';
import { formatWhen, fromInput, toDateTimeInput } from './dates';
import { EditForm, invalidOf } from './EditForm';
import type { ViewProps } from './useStore';

const PRIORITY_LABEL: Record<Priority, string> = { low: 'Low', normal: 'Normal', high: 'High' };
const NO_DUE_DATE = Number.MAX_SAFE_INTEGER;

export function openTasksByDue(tasks: Task[]): Task[] {
  return tasks
    .filter((task) => task.doneAt === null)
    .sort((a, b) => (a.dueAt ?? NO_DUE_DATE) - (b.dueAt ?? NO_DUE_DATE) || a.id - b.id);
}

export function TasksView(view: ViewProps) {
  const { store } = view;
  const [title, setTitle] = useState('');
  const [error, setError] = useState<InvalidError | null>(null);

  const add = async (event: FormEvent) => {
    event.preventDefault();
    const result = await store.createTask({ title, notes: '', dueAt: null, priority: 'normal' });
    setError(result.ok ? null : invalidOf(result.error));
    if (result.ok) setTitle('');
  };

  const open = openTasksByDue(store.tasks);
  const done = store.tasks.filter((task) => task.doneAt !== null).sort((a, b) => (b.doneAt ?? 0) - (a.doneAt ?? 0));

  return (
    <>
      <form className="quick-add" onSubmit={add}>
        <input
          className="input"
          aria-label="New task"
          placeholder="Add a task"
          value={title}
          aria-invalid={error !== null}
          onChange={(event) => {
            setTitle(event.target.value);
            setError(null);
          }}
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
      {store.loaded && store.tasks.length === 0 && <p className="empty">No tasks yet</p>}
      {open.length > 0 && <TaskList {...view} tasks={open} />}
      {done.length > 0 && (
        <section>
          <h2>Done</h2>
          <TaskList {...view} tasks={done} />
        </section>
      )}
    </>
  );
}

export function TaskList({ tasks, ...view }: ViewProps & { tasks: Task[] }) {
  return (
    <ul className="list">
      {tasks.map((task) => (
        <TaskRow key={task.id} {...view} task={task} />
      ))}
    </ul>
  );
}

function TaskRow({ task, store, now, onDeleted }: ViewProps & { task: Task }) {
  const [editing, setEditing] = useState(false);
  const rowButton = useRef<HTMLButtonElement>(null);
  const state = task.doneAt !== null ? 'done' : task.dueAt !== null && task.dueAt < now ? 'overdue' : undefined;

  const close = () => {
    setEditing(false);
    rowButton.current?.focus();
  };

  return (
    <li className="row" data-state={state}>
      <div className="row-head">
        <input
          type="checkbox"
          className="row-check"
          aria-label={`Done: ${task.title}`}
          checked={task.doneAt !== null}
          onChange={(event) => void store.setTaskDone(task.id, event.target.checked)}
        />
        <button
          type="button"
          ref={rowButton}
          className="row-main"
          aria-expanded={editing}
          onClick={() => setEditing(!editing)}
        >
          <span className="row-text">
            <span className="row-title">{task.title}</span>
            {task.doneAt !== null ? (
              <span className="row-meta">Done {formatWhen(task.doneAt, now)}</span>
            ) : (
              task.dueAt !== null && <span className="row-meta">Due {formatWhen(task.dueAt, now)}</span>
            )}
          </span>
          {state === 'overdue' && <span className="pill pill-overdue">Overdue</span>}
          <span className={`pill pill-${task.priority}`}>{PRIORITY_LABEL[task.priority]}</span>
        </button>
      </div>
      {editing && <TaskForm task={task} store={store} onClose={close} onDeleted={onDeleted} />}
    </li>
  );
}

function TaskForm({
  task,
  store,
  onClose,
  onDeleted,
}: Pick<ViewProps, 'store' | 'onDeleted'> & { task: Task; onClose: () => void }) {
  const [title, setTitle] = useState(task.title);
  const [notes, setNotes] = useState(task.notes);
  const [due, setDue] = useState(task.dueAt === null ? '' : toDateTimeInput(task.dueAt));
  const [priority, setPriority] = useState(task.priority);
  const [error, setError] = useState<InvalidError | null>(null);

  const save = async () => {
    const result = await store.updateTask(task.id, { title, notes, dueAt: fromInput(due), priority });
    if (result.ok) onClose();
    else setError(invalidOf(result.error));
  };

  const remove = async () => {
    const result = await store.deleteTask(task.id);
    if (result.ok) onDeleted(task.title, () => void store.restoreTask(task.id));
  };

  return (
    <EditForm label={`Edit ${task.title}`} error={error} onSave={save} onCancel={onClose} onDelete={remove}>
      <label className="field">
        Title
        <input
          className="input"
          value={title}
          autoFocus
          aria-invalid={error?.field === 'title'}
          onChange={(event) => setTitle(event.target.value)}
        />
      </label>
      <label className="field">
        Notes
        <textarea className="input" value={notes} onChange={(event) => setNotes(event.target.value)} />
      </label>
      <div className="fields">
        <label className="field">
          Due
          <input
            className="input"
            type="datetime-local"
            value={due}
            onChange={(event) => setDue(event.target.value)}
          />
        </label>
        <label className="field">
          Priority
          <select
            className="input"
            value={priority}
            onChange={(event) => setPriority(event.target.value as Priority)}
          >
            {Object.entries(PRIORITY_LABEL).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
      </div>
    </EditForm>
  );
}
