import { useEffect, useState } from 'react';

const DAY_MS = 86_400_000;

/** The current time, refreshed every 30 seconds so overdue marks and "today" stay current. */
export function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

export function startOfDay(ms: number): number {
  const date = new Date(ms);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

export function startOfNextDay(ms: number): number {
  const date = new Date(ms);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1).getTime();
}

export function nextFullHour(ms: number): number {
  const date = new Date(ms);
  date.setHours(date.getHours() + 1, 0, 0, 0);
  return date.getTime();
}

const pad = (value: number) => String(value).padStart(2, '0');

export function toDateInput(ms: number): string {
  const date = new Date(ms);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function toDateTimeInput(ms: number): string {
  const date = new Date(ms);
  return `${toDateInput(ms)}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function fromInput(value: string): number | null {
  if (value === '') return null;
  // A bare date string parses as UTC midnight; with a time and no offset it parses as local time.
  const ms = new Date(value.length === 10 ? `${value}T00:00` : value).getTime();
  return Number.isNaN(ms) ? null : ms;
}

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const dayFormat = new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short' });
const dayWithYearFormat = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });

export function formatDay(ms: number, now: number): string {
  const days = Math.round((startOfDay(ms) - startOfDay(now)) / DAY_MS);
  if (days === 0) return 'today';
  if (days === 1) return 'tomorrow';
  if (days === -1) return 'yesterday';
  const sameYear = new Date(ms).getFullYear() === new Date(now).getFullYear();
  return (sameYear ? dayFormat : dayWithYearFormat).format(ms);
}

export function formatWhen(ms: number, now: number, allDay = false): string {
  return allDay ? formatDay(ms, now) : `${formatDay(ms, now)}, ${timeFormat.format(ms)}`;
}
