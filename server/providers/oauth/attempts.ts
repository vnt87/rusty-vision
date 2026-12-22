/** The browser sign-in in progress for one provider, and why the last one failed. */
export interface Attempt { close(): void; error?: string; done: boolean }

const attempts = new Map<string, Attempt>();
const refreshing = new Map<string, Promise<unknown>>();

export const attempt = (key: string) => attempts.get(key);

export function cancelAttempt(key: string) {
  attempts.get(key)?.close();
  attempts.delete(key);
}

export function startAttempt(key: string, close: () => void): Attempt {
  cancelAttempt(key);
  const next: Attempt = { close, done: false };
  attempts.set(key, next);
  return next;
}

/** Waits for the browser in the background. A newer attempt replaces this one. */
export function finishAttempt(key: string, state: Attempt, work: (current: () => boolean) => Promise<void>) {
  void work(() => attempts.get(key) === state)
    .catch(error => { state.error = String(error?.message ?? error); })
    .finally(() => { state.done = true; });
}

/** Refresh tokens can be single-use, so refreshes for one key run one at a time. */
export function oneAtATime<T>(key: string, work: () => Promise<T>): Promise<T> {
  const previous = refreshing.get(key) ?? Promise.resolve();
  // fail-open: an earlier failed refresh was already reported to its own caller.
  const next = previous.catch(() => {}).then(work);
  refreshing.set(key, next);
  return next;
}
