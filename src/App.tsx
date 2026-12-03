import { useEffect, useState } from 'react';
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';
import emblem from './assets/kancil-emblem.webp';

const VIEWS = [
  { id: 'today', label: 'Today', empty: 'Nothing is due today' },
  { id: 'tasks', label: 'Tasks', empty: 'No tasks yet' },
  { id: 'events', label: 'Events', empty: 'No events yet' },
  { id: 'settings', label: 'Settings', empty: null },
] as const;

type View = (typeof VIEWS)[number];

export function App() {
  const [view, setView] = useState<View>(VIEWS[0]);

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
      <main className="main">
        <h1>{view.label}</h1>
        {view.empty === null ? <Settings /> : <p className="empty">{view.empty}</p>}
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
