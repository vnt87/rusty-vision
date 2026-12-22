// Sign-in tokens, sealed with the desktop's secret box and kept beside the
// provider settings. There is no plain-text fallback.
import { API_ENV } from '../../../shared/api-environment.ts';
import { withProviderConfigLock } from '../config-lock.ts';
import { openCredential, sealVerified, type SecretBox } from '../desktop-secrets.ts';
import { readConfigBytes, writePrivateConfig } from '../private-config.ts';

const file = (configPath: string) => configPath + '.sign-in';
const scope = (id: string, server: string) => JSON.stringify(['opentv-sign-in-v1', API_ENV, id, server]);

async function readAll(configPath: string): Promise<Record<string, string>> {
  try {
    const raw = await readConfigBytes(file(configPath));
    return raw ? JSON.parse(raw.toString('utf8')) : {};
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return {};
    throw error;
  }
}

export async function readRecord<T>(configPath: string, box: SecretBox, id: string, server: string): Promise<T | undefined> {
  const sealed = (await readAll(configPath))[id];
  if (!sealed) return;
  const decoded = await openCredential<{ record: T }>(box, sealed, scope(id, server));
  return decoded?.record;
}

/** Writes one record, or removes it when `record` is undefined. */
export async function writeRecord(configPath: string, box: SecretBox, id: string, server: string, record?: unknown) {
  await withProviderConfigLock(file(configPath), async assertLocked => {
    const all = await readAll(configPath);
    if (record === undefined) delete all[id];
    else all[id] = await sealVerified(box, JSON.stringify({ scope: scope(id, server), record }));
    await writePrivateConfig(file(configPath), JSON.stringify(all), false, assertLocked);
  });
}
