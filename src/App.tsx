import { useEffect, useRef, useState, type ReactNode } from 'react';
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';
import emblem from './assets/kancil-emblem.webp';
import { startOfDay, useNow } from './dates';
import { EventsView } from './EventsView';
import { TasksView } from './TasksView';
import { TodayView } from './TodayView';
import { Toasts, useToasts } from './Toasts';
import { useStore, type ViewProps } from './useStore';

interface View {
  id: string;
  label: string;
  Content: (props: ViewProps) => ReactNode;
}

const VIEWS: readonly View[] = [
  { id: 'today', label: 'Today', Content: TodayView },
  { id: 'tasks', label: 'Tasks', Content: TasksView },
  { id: 'events', label: 'Events', Content: EventsView },
  { id: 'settings', label: 'Settings', Content: Settings },
];

export function App() {
  const [view, setView] = useState(VIEWS[0]);
  const now = useNow();
  const { toasts, dismiss, reportError, deleted } = useToasts();
  const store = useStore(startOfDay(now), reportError);
  const main = useRef<HTMLElement>(null);

  // The deleted row took keyboard focus with it. From <main>, Tab reaches the toast's Undo first.
  const onDeleted = (title: string, undo: () => void) => {
    deleted(title, undo);
    main.current?.focus();
  };

  return (
    <div className="app">
      <nav className="sidebar" aria-label="Views">
        <div className="sidebar-head">
          <img className="emblem" src={emblem} alt="" />
          <span className="wordmark">Kancil</span>
        </div>
        {VIEWS.map((item) => (
          <button key={item.id} type="button" className="nav-item" aria-current={item.id === view.id ? 'page' : undefined} onClick={() => setView(item)}>
            {item.label}
          </button>
        ))}
      </nav>
      <main className="main" ref={main} tabIndex={-1}>
        <Toasts toasts={toasts} dismiss={dismiss} />
        <h1>{view.label}</h1>
        <view.Content store={store} now={now} onDeleted={onDeleted} />
      </main>
    </div>
  );
}

function Settings() {
  const [startsAtLogin, setStartsAtLogin] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  const run = (action: () => Promise<void>) => {
    setError(null);
    action().catch((cause: unknown) => setError(String(cause)));
  };

  useEffect(() => run(async () => setStartsAtLogin(await isEnabled())), []);

  const setAutostart = (on: boolean) =>
    run(async () => {
      await (on ? enable() : disable());
      setStartsAtLogin(await isEnabled());
    });

  const sendTest = () =>
    run(async () => {
      const granted = (await isPermissionGranted()) || (await requestPermission()) === 'granted';
      if (!granted) throw new Error('Notifications are turned off for Kancil in your system settings.');
      sendNotification({ title: 'Kancil', body: 'Event reminders will appear like this.' });
    });

  return (
    <section className="settings">
      <label className="check">
        <input type="checkbox" checked={startsAtLogin ?? false} disabled={startsAtLogin === null} onChange={(event) => setAutostart(event.target.checked)} />
        Start Kancil when you log in
      </label>
      <button type="button" className="button" onClick={sendTest}>
        Send a test notification
      </button>
      {error !== null && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
