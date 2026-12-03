import { useCallback, useEffect, useRef, useState } from 'react';
import type { AppError } from './api';

const UNDO_MS = 5_000;

interface Toast {
  id: number;
  message: string;
  /** Present on a delete toast, which closes by itself. An error toast stays until dismissed. */
  undo?: () => void;
}

export function useToasts() {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(0);

  const dismiss = useCallback((id: number) => setToasts((list) => list.filter((toast) => toast.id !== id)), []);
  const push = useCallback((toast: Omit<Toast, 'id'>) => {
    const id = nextId.current++;
    setToasts((list) => [...list, { ...toast, id }]);
  }, []);
  const reportError = useCallback((error: AppError) => push({ message: describe(error) }), [push]);
  const deleted = useCallback((title: string, undo: () => void) => push({ message: `Deleted ${title}`, undo }), [push]);

  return { toasts, dismiss, reportError, deleted };
}

function describe(error: AppError): string {
  switch (error.kind) {
    case 'notFound':
      return 'That item no longer exists.';
    case 'invalid':
    case 'storage':
      return error.message;
  }
}

export function Toasts({ toasts, dismiss }: { toasts: Toast[]; dismiss: (id: number) => void }) {
  return (
    <div className="toasts" role="region" aria-label="Notifications" aria-live="polite">
      {toasts.map((toast) => (
        <ToastItem key={toast.id} toast={toast} dismiss={dismiss} />
      ))}
    </div>
  );
}

function ToastItem({ toast: { id, message, undo }, dismiss }: { toast: Toast; dismiss: (id: number) => void }) {
  // The countdown waits while the pointer or keyboard focus is on the toast, so Undo stays reachable.
  const [paused, setPaused] = useState(false);

  useEffect(() => {
    if (undo === undefined || paused) return;
    const timer = setTimeout(() => dismiss(id), UNDO_MS);
    return () => clearTimeout(timer);
  }, [id, undo, paused, dismiss]);

  return (
    <div
      className="toast"
      role={undo === undefined ? 'alert' : undefined}
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      onFocus={() => setPaused(true)}
      onBlur={() => setPaused(false)}
    >
      <span>{message}</span>
      {undo === undefined ? (
        <button type="button" className="button-secondary compact" onClick={() => dismiss(id)}>
          Dismiss
        </button>
      ) : (
        <button
          type="button"
          className="button-secondary compact"
          onClick={() => {
            dismiss(id);
            undo();
          }}
        >
          Undo
        </button>
      )}
    </div>
  );
}
