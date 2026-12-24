// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';

export type Severity = 'error' | 'info' | 'success' | 'warning';

export interface Message {
  key: number;
  message: string;
  severity: Severity;
  /** Milliseconds. Null keeps the message until it is closed. */
  duration: number | null;
}

export const shortMessageMs = 1500;
export const longMessageMs = 2750;

let nextKey = 1;

export const useMessagesStore = create<{ messages: Message[] }>()(() => ({ messages: [] }));

export const messagesActions = {
  /** Shows a message to the user. A plain string is an error, which stays until it is closed. */
  push: (input: string | (Partial<Message> & { message: string })) => {
    const {
      message,
      severity = 'error',
      duration,
    }: Partial<Message> & { message: string } = typeof input === 'string'
      ? { message: input }
      : input;
    const defaultDuration = severity === 'error' ? null : shortMessageMs;
    const entry: Message = {
      key: nextKey,
      message,
      severity,
      duration: duration === undefined ? defaultDuration : duration,
    };
    nextKey += 1;
    useMessagesStore.setState((state) => ({ messages: [...state.messages, entry] }));
  },
  remove: (key: number) =>
    useMessagesStore.setState((state) => ({
      messages: state.messages.filter((it) => it.key !== key),
    })),
};

/** Reports a failure to the user. A request that was cancelled on purpose is not a failure. */
export const reportError = (error: unknown): void => {
  if (error instanceof Error && error.name === 'AbortError') {
    return;
  }
  messagesActions.push(error instanceof Error ? error.message : String(error));
};
