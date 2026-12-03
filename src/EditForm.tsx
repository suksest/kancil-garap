import type { FormEvent, ReactNode } from 'react';
import type { AppError, InvalidError } from './api';

export function invalidOf(error: AppError): InvalidError | null {
  return error.kind === 'invalid' ? error : null;
}

interface EditFormProps {
  label: string;
  error: InvalidError | null;
  onSave: () => void;
  onCancel: () => void;
  onDelete: () => void;
  children: ReactNode;
}

export function EditForm({ label, error, onSave, onCancel, onDelete, children }: EditFormProps) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSave();
  };

  return (
    <form
      className="edit"
      aria-label={label}
      onSubmit={submit}
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return;
        event.preventDefault();
        onCancel();
      }}
    >
      {children}
      {error !== null && (
        <p className="error" role="alert">
          {error.message}
        </p>
      )}
      <div className="actions">
        <button type="submit" className="button">
          Save
        </button>
        <button type="button" className="button-secondary" onClick={onCancel}>
          Cancel
        </button>
        <button type="button" className="button-danger" onClick={onDelete}>
          Delete
        </button>
      </div>
    </form>
  );
}
