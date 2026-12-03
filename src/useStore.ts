import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api';
import type { AppError, CalendarEvent, EventId, EventInput, Result, Task, TaskId, TaskInput } from './api';

/**
 * Holds the task and event lists. The database is the source of truth: every mutation reloads both
 * lists instead of patching them. Errors other than `invalid` go to `report`; the form that sent the
 * input shows an `invalid` error itself.
 */
export function useStore(today: number, report: (error: AppError) => void) {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [events, setEvents] = useState<CalendarEvent[]>([]);
  const [loaded, setLoaded] = useState(false);
  const latest = useRef(0);

  const reload = useCallback(async () => {
    const request = ++latest.current;
    const [taskResult, eventResult] = await Promise.all([api.taskList(), api.eventList()]);
    if (request !== latest.current) return;
    if (taskResult.ok) setTasks(taskResult.value);
    else report(taskResult.error);
    if (eventResult.ok) setEvents(eventResult.value);
    else report(eventResult.error);
    setLoaded(true);
  }, [report]);

  // Each event's nextStart counts from the start of today, so a new day needs fresh lists.
  useEffect(() => {
    void reload();
  }, [reload, today]);

  const mutate = useCallback(
    async <T>(command: Promise<Result<T>>): Promise<Result<T>> => {
      const result = await command;
      if (!result.ok && result.error.kind !== 'invalid') report(result.error);
      await reload();
      return result;
    },
    [reload, report],
  );

  return {
    tasks,
    events,
    loaded,
    createTask: (input: TaskInput) => mutate(api.taskCreate(input)),
    updateTask: (id: TaskId, input: TaskInput) => mutate(api.taskUpdate(id, input)),
    setTaskDone: (id: TaskId, done: boolean) => mutate(api.taskSetDone(id, done)),
    deleteTask: (id: TaskId) => mutate(api.taskDelete(id)),
    restoreTask: (id: TaskId) => mutate(api.taskRestore(id)),
    createEvent: (input: EventInput) => mutate(api.eventCreate(input)),
    updateEvent: (id: EventId, input: EventInput) => mutate(api.eventUpdate(id, input)),
    deleteEvent: (id: EventId) => mutate(api.eventDelete(id)),
    restoreEvent: (id: EventId) => mutate(api.eventRestore(id)),
  };
}

export type Store = ReturnType<typeof useStore>;

export interface ViewProps {
  store: Store;
  now: number;
  onDeleted: (title: string, undo: () => void) => void;
}
