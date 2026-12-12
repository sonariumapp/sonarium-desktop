import { backendHttp } from './client';
import { deviceTokenStore } from './deviceTokenStore';
import {
  accountSchema,
  downloadsSchema,
  favoritesSchema,
  historyAppendSchema,
  historySchema,
  lyricsSchema,
  pairingCodeSchema,
  registeredDeviceSchema,
  settingsSchema,
  type Account,
  type Download,
  type DownloadStatus,
  type Favorite,
  type FavoriteKind,
  type HistoryRecord,
  type JsonObject,
  type LyricsRecord,
  type PairingCode,
  type RegisteredDevice,
  type SettingsSync,
} from './schemas';

export type RegisterDeviceInput = {
  name: string;
  platform: string;
  pairingCode?: string;
};

export type SettingsUpdate = {
  baseRevision?: number;
  values: JsonObject;
};

export type FavoriteInput = {
  kind: FavoriteKind;
  itemId: string;
  payload: JsonObject;
  createdAt?: string;
};

export type HistoryInput = {
  payload: JsonObject;
  playedAt?: string;
};

export type DownloadInput = {
  trackId: string;
  status: DownloadStatus;
  payload: JsonObject;
};

export const registerDevice = async (
  input: RegisterDeviceInput,
): Promise<RegisteredDevice> => {
  const device = await backendHttp.post(
    '/v1/auth/device',
    {
      name: input.name,
      platform: input.platform,
      ...(input.pairingCode ? { pairing_code: input.pairingCode } : {}),
    },
    { schema: registeredDeviceSchema },
  );

  await deviceTokenStore.saveCredentials(device);
  return device;
};

export const createPairingCode = (): Promise<PairingCode> =>
  backendHttp.post(
    '/v1/auth/pairing-code',
    {},
    {
      auth: true,
      schema: pairingCodeSchema,
    },
  );

export const getMe = (): Promise<Account> =>
  backendHttp.get('/v1/me', { auth: true, schema: accountSchema });

export const revokeDevice = async (): Promise<void> => {
  await backendHttp.post('/v1/auth/revoke', {}, { auth: true });
  await deviceTokenStore.clearCredentials();
};

export const getSettings = (): Promise<SettingsSync> =>
  backendHttp.get('/v1/sync/settings', { auth: true, schema: settingsSchema });

export const putSettings = (update: SettingsUpdate): Promise<SettingsSync> =>
  backendHttp.put(
    '/v1/sync/settings',
    { base_revision: update.baseRevision, values: update.values },
    { auth: true, schema: settingsSchema },
  );

export const getFavorites = (): Promise<Favorite[]> =>
  backendHttp.get('/v1/sync/favorites', {
    auth: true,
    schema: favoritesSchema,
  });

export const putFavorite = async (input: FavoriteInput): Promise<void> => {
  const path = `/v1/sync/favorites/${input.kind}/${encodeURIComponent(
    input.itemId,
  )}`;
  await backendHttp.put(
    path,
    { payload: input.payload, created_at: input.createdAt },
    { auth: true },
  );
};

export const getHistory = (limit = 50): Promise<HistoryRecord[]> =>
  backendHttp.get('/v1/sync/history', {
    auth: true,
    query: { limit },
    schema: historySchema,
  });

export const postHistory = (items: HistoryInput[]): Promise<number> =>
  backendHttp.post(
    '/v1/sync/history',
    {
      items: items.map((item) => ({
        payload: item.payload,
        played_at: item.playedAt,
      })),
    },
    { auth: true, schema: historyAppendSchema },
  );

export const getDownloads = (): Promise<Download[]> =>
  backendHttp.get('/v1/sync/downloads', {
    auth: true,
    schema: downloadsSchema,
  });

export const putDownload = async (input: DownloadInput): Promise<void> => {
  await backendHttp.put(
    `/v1/sync/downloads/${encodeURIComponent(input.trackId)}`,
    { status: input.status, payload: input.payload },
    { auth: true },
  );
};

export const getLyrics = (
  artist: string,
  title: string,
): Promise<LyricsRecord> =>
  backendHttp.get('/v1/catalog/lyrics', {
    query: { artist, title },
    schema: lyricsSchema,
  });
