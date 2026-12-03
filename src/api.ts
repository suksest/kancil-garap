// The only module that calls invoke. The types mirror the JSON that src-tauri/src/model.rs and
// src-tauri/src/commands.rs produce and accept.
import { invoke, type InvokeArgs } from '@tauri-apps/api/core';

declare const brand: unique symbol;
type Brand<T, Name extends string> = T & { readonly [brand]: Name };

export type TaskId = Brand<number, 'TaskId'>;
export type EventId = Brand<number, 'EventId'>;
/** UTC epoch milliseconds. */
export type Timestamp = number;

export type Priority = 'low' | 'normal' | 'high';
export type Repeat = 'none' | 'daily' | 'weekly' | 'monthly' | 'yearly';

export interface Task {
  id: TaskId;
  title: string;
  notes: string;
  dueAt: Timestamp | null;
  priority: Priority;
  doneAt: Timestamp | null;
  createdAt: Timestamp;
  updatedAt: Timestamp;
}

export interface TaskInput {
  title: string;
  notes: string;
  dueAt: Timestamp | null;
  priority: Priority;
}

/** An event as `event_list` returns it. Named so it does not shadow the DOM's `Event`. */
export interface CalendarEvent {
  id: EventId;
  title: string;
  notes: string;
  startsAt: Timestamp;
  endsAt: Timestamp | null;
  allDay: boolean;
  repeat: Repeat;
  repeatUntil: Timestamp | null;
  remindMinutes: number;
  /** The first start at or after the start of today, or null when no occurrence is left. */
  nextStart: Timestamp | null;
  createdAt: Timestamp;
  updatedAt: Timestamp;
}

export interface EventInput {
  title: string;
  notes: string;
  startsAt: Timestamp;
  endsAt: Timestamp | null;
  allDay: boolean;
  repeat: Repeat;
  repeatUntil: Timestamp | null;
  remindMinutes: number;
}

export type InvalidField = 'title' | 'endsAt' | 'repeatUntil' | 'remindMinutes';
export type InvalidError = { kind: 'invalid'; field: InvalidField; message: string };
export type AppError = InvalidError | { kind: 'notFound' } | { kind: 'storage'; message: string };
export type Result<T> = { ok: true; value: T } | { ok: false; error: AppError };

async function call<T>(command: string, args?: InvokeArgs): Promise<Result<T>> {
  try {
    return { ok: true, value: await invoke<T>(command, args) };
  } catch (cause) {
    return { ok: false, error: toAppError(cause) };
  }
}

// Commands reject with a tagged object. Tauri rejects with a plain string when it cannot run the
// command at all, for example when an argument does not deserialize.
function toAppError(cause: unknown): AppError {
  if (typeof cause === 'object' && cause !== null && 'kind' in cause) return cause as AppError;
  return { kind: 'storage', message: String(cause) };
}

export const taskList = () => call<Task[]>('task_list');
export const taskCreate = (input: TaskInput) => call<Task>('task_create', { input });
export const taskUpdate = (id: TaskId, input: TaskInput) => call<Task>('task_update', { id, input });
export const taskSetDone = (id: TaskId, done: boolean) => call<Task>('task_set_done', { id, done });
export const taskDelete = (id: TaskId) => call<null>('task_delete', { id });
export const taskRestore = (id: TaskId) => call<null>('task_restore', { id });

export const eventList = () => call<CalendarEvent[]>('event_list');
export const eventCreate = (input: EventInput) => call<CalendarEvent>('event_create', { input });
export const eventUpdate = (id: EventId, input: EventInput) => call<CalendarEvent>('event_update', { id, input });
export const eventDelete = (id: EventId) => call<null>('event_delete', { id });
export const eventRestore = (id: EventId) => call<null>('event_restore', { id });
