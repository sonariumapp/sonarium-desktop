import { BackendApiError, backendHttp } from './client';
import { deviceTokenStore } from './deviceTokenStore';
import {
  accountSchema,
  catalogTrackSchema,
  desktopReleaseSchema,
  downloadsSchema,
  favoritesSchema,
  historyAppendSchema,
  historySchema,
  latestReleaseSchema,
  lyricsSchema,
  pairingCodeSchema,
  playlistsSchema,
  registeredDeviceSchema,
  resolveMappingsSchema,
  settingsSchema,
  streamHealthSchema,
  topMappingSchema,
  type Account,
  type CatalogTrack,
  type DesktopRelease,
  type Download,
  type DownloadStatus,
  type Favorite,
  type FavoriteKind,
  type HistoryRecord,
  type JsonObject,
  type LatestRelease,
  type LyricsRecord,
  type PairingCode,
  type PlaylistSummary,
  type RegisteredDevice,
  type ResolveMappingResult,
  type SettingsSync,
  type StreamHealth,
  type TopMapping,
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

export const health = async (): Promise<boolean> => {
  try {
    await backendHttp.get('/health');
    return true;
  } catch {
    return false;
  }
};

export const ready = async (): Promise<boolean> => {
  try {
    await backendHttp.get('/ready');
    return true;
  } catch {
    return false;
  }
};

export const deleteFavorite = async (
  kind: FavoriteKind,
  itemId: string,
): Promise<void> => {
  await backendHttp.delete(
    `/v1/sync/favorites/${kind}/${encodeURIComponent(itemId)}`,
    { auth: true },
  );
};

export const deleteDownload = async (trackId: string): Promise<void> => {
  await backendHttp.delete(
    `/v1/sync/downloads/${encodeURIComponent(trackId)}`,
    { auth: true },
  );
};

export const getPlaylists = (): Promise<PlaylistSummary[]> =>
  backendHttp.get('/v1/sync/playlists', {
    auth: true,
    schema: playlistsSchema,
  });

export type PlaylistInput = {
  name: string;
  description?: string;
  items: JsonObject[];
};

export const putPlaylist = async (
  id: string,
  input: PlaylistInput,
): Promise<void> => {
  await backendHttp.put(
    `/v1/sync/playlists/${encodeURIComponent(id)}`,
    {
      name: input.name,
      description: input.description,
      items: input.items,
    },
    { auth: true },
  );
};

export const deletePlaylist = async (id: string): Promise<void> => {
  await backendHttp.delete(`/v1/sync/playlists/${encodeURIComponent(id)}`, {
    auth: true,
  });
};

export type MappingLookup = {
  artist: string;
  title: string;
  source: string;
  authorId?: string;
};

export const getTopMapping = async (
  lookup: MappingLookup,
): Promise<TopMapping | undefined> => {
  try {
    return await backendHttp.post(
      '/v1/mappings/top',
      {
        artist: lookup.artist,
        title: lookup.title,
        source: lookup.source,
        ...(lookup.authorId ? { author_id: lookup.authorId } : {}),
      },
      { optionalAuth: true, schema: topMappingSchema },
    );
  } catch (error) {
    if (error instanceof BackendApiError && error.status === 404) {
      return undefined;
    }
    throw error;
  }
};

export const resolveMappings = (
  tracks: MappingLookup[],
): Promise<ResolveMappingResult[]> =>
  backendHttp.post(
    '/v1/mappings/resolve',
    {
      tracks: tracks.map((t) => ({
        artist: t.artist,
        title: t.title,
        source: t.source,
        ...(t.authorId ? { author_id: t.authorId } : {}),
      })),
    },
    { optionalAuth: true, schema: resolveMappingsSchema },
  );

export const putMapping = async (
  lookup: MappingLookup & { streamId: string },
): Promise<void> => {
  await backendHttp.put(
    '/v1/mappings',
    {
      artist: lookup.artist,
      title: lookup.title,
      source: lookup.source,
      stream_id: lookup.streamId,
      ...(lookup.authorId ? { author_id: lookup.authorId } : {}),
    },
    { optionalAuth: true },
  );
};

export const deleteMapping = async (lookup: MappingLookup): Promise<void> => {
  await backendHttp.delete('/v1/mappings', {
    body: {
      artist: lookup.artist,
      title: lookup.title,
      source: lookup.source,
      ...(lookup.authorId ? { author_id: lookup.authorId } : {}),
    },
    optionalAuth: true,
  });
};

export const getTrack = async (
  provider: string,
  id: string,
): Promise<CatalogTrack | undefined> => {
  try {
    return await backendHttp.get(
      `/v1/catalog/tracks/${encodeURIComponent(provider)}/${encodeURIComponent(id)}`,
      { schema: catalogTrackSchema },
    );
  } catch (error) {
    if (error instanceof BackendApiError && error.status === 404) {
      return undefined;
    }
    throw error;
  }
};

export const putTrack = async (
  provider: string,
  id: string,
  payload: JsonObject,
  ttlHours?: number,
): Promise<void> => {
  await backendHttp.put(
    `/v1/catalog/tracks/${encodeURIComponent(provider)}/${encodeURIComponent(id)}`,
    { payload, ttl_hours: ttlHours },
    { auth: true },
  );
};

export const putLyrics = async (input: {
  artist: string;
  title: string;
  payload: JsonObject;
  source?: string;
  ttlHours?: number;
}): Promise<void> => {
  await backendHttp.put(
    '/v1/catalog/lyrics',
    {
      artist: input.artist,
      title: input.title,
      payload: input.payload,
      source: input.source,
      ttl_hours: input.ttlHours,
    },
    { auth: true },
  );
};

export const getStreamHealth = (
  provider: string,
  streamId: string,
): Promise<StreamHealth> =>
  backendHttp.get('/v1/catalog/stream-health', {
    query: { provider, stream_id: streamId },
    schema: streamHealthSchema,
  });

export const reportStreamHealth = async (
  provider: string,
  streamId: string,
  ok: boolean,
): Promise<void> => {
  await backendHttp.post(
    '/v1/catalog/stream-health',
    { provider, stream_id: streamId, ok },
    { auth: true },
  );
};

export const getLatestRelease = (): Promise<LatestRelease> =>
  backendHttp.get('/v1/releases/latest', { schema: latestReleaseSchema });

export const getLatestDesktopRelease = (
  platform: string,
  arch?: string,
): Promise<DesktopRelease> =>
  backendHttp.get('/v1/releases/desktop/latest', {
    query: { platform, ...(arch ? { arch } : {}) },
    schema: desktopReleaseSchema,
  });
