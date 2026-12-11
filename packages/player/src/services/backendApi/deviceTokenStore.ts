import { LazyStore } from '@tauri-apps/plugin-store';
import { z } from 'zod';

import { Logger } from '../logger';

const STORE_FILE = 'backend-device.json';
const CREDENTIALS_KEY = 'credentials';

const credentialsSchema = z.object({
  accountId: z.string().min(1),
  deviceId: z.string().min(1),
  token: z.string().min(1),
});

export type DeviceCredentials = z.infer<typeof credentialsSchema>;

const store = new LazyStore(STORE_FILE);
let cached: DeviceCredentials | null = null;
let loading: Promise<DeviceCredentials | null> | null = null;

const readFromDisk = async (): Promise<DeviceCredentials | null> => {
  const raw = await store.get<unknown>(CREDENTIALS_KEY);
  if (raw == null) {
    return null;
  }

  const result = credentialsSchema.safeParse(raw);
  if (!result.success) {
    Logger.http.warn('Stored backend device credentials are corrupted');
    return null;
  }

  return result.data;
};

const load = (): Promise<DeviceCredentials | null> => {
  loading ??= readFromDisk()
    .catch((error: unknown) => {
      Logger.http.warn(
        `Could not load backend device credentials: ${String(error)}`,
      );
      return null;
    })
    .then((credentials) => {
      cached = credentials;
      return credentials;
    });
  return loading;
};

export const deviceTokenStore = {
  load,

  getCached: (): DeviceCredentials | null => cached,

  getToken: async (): Promise<string | null> => {
    const credentials = cached ?? (await load());
    return credentials?.token ?? null;
  },

  saveCredentials: async (credentials: DeviceCredentials): Promise<void> => {
    const parsed = credentialsSchema.parse(credentials);
    cached = parsed;
    loading = Promise.resolve(parsed);
    await store.set(CREDENTIALS_KEY, parsed);
    await store.save();
  },

  clearCredentials: async (): Promise<void> => {
    cached = null;
    loading = Promise.resolve(null);
    await store.delete(CREDENTIALS_KEY);
    await store.save();
  },
};

export const initializeDeviceTokenStore = async (): Promise<void> => {
  await load();
};
