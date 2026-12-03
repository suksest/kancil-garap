import { startOfDay, startOfNextDay } from './dates';
import { EventList, upcomingEvents } from './EventsView';
import { TaskList, openTasksByDue } from './TasksView';
import type { ViewProps } from './useStore';

export function TodayView(view: ViewProps) {
  const { store, now } = view;
  if (!store.loaded) return null;

  const today = startOfDay(now);
  const tomorrow = startOfNextDay(now);
  const tasks = openTasksByDue(store.tasks).filter((task) => task.dueAt !== null && task.dueAt < tomorrow);
  const events = upcomingEvents(store.events).filter(
    (event) => event.nextStart !== null && event.nextStart >= today && event.nextStart < tomorrow,
  );

  if (tasks.length === 0 && events.length === 0) return <p className="empty">Nothing is due today</p>;

  return (
    <>
      {tasks.length > 0 && (
        <section>
          <h2>Tasks</h2>
          <TaskList {...view} tasks={tasks} />
        </section>
      )}
      {events.length > 0 && (
        <section>
          <h2>Events</h2>
          <EventList {...view} events={events} />
        </section>
      )}
    </>
  );
}
