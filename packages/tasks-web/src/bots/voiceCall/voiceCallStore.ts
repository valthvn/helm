import { useSyncExternalStore } from "react";

/* Chats with their voice call panel open, by scoped thread key. */
const openCalls = new Set<string>();
const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function isVoiceCallOpen(threadKey: string): boolean {
  return openCalls.has(threadKey);
}

export function setVoiceCallOpen(threadKey: string, open: boolean): void {
  if (open === openCalls.has(threadKey)) return;
  if (open) openCalls.add(threadKey);
  else openCalls.delete(threadKey);
  for (const listener of listeners) listener();
}

export function useVoiceCallOpen(threadKey: string | null): boolean {
  return useSyncExternalStore(
    subscribe,
    () => threadKey !== null && openCalls.has(threadKey),
    () => false,
  );
}
