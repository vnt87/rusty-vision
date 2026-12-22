let pending: Promise<typeof import('./adapters.ts')> | undefined;

export function loadAgentAdapters() {
  pending ??= import('./adapters.ts').catch(error => {
    pending = undefined;
    throw error;
  });
  return pending;
}
