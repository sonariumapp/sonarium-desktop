import { z } from 'zod';

const objectSchema = z.record(z.string(), z.unknown());
const timestampSchema = z.string().min(1);

export type JsonObject = z.infer<typeof objectSchema>;

export const registeredDeviceSchema = z
  .object({
    account_id: z.string().min(1),
    device_id: z.string().min(1),
    token: z.string().min(1),
  })
  .transform((wire) => ({
    accountId: wire.account_id,
    deviceId: wire.device_id,
    token: wire.token,
  }));

export type RegisteredDevice = z.infer<typeof registeredDeviceSchema>;

export const pairingCodeSchema = z
  .object({
    code: z.string().min(1),
    expires_at: timestampSchema,
  })
  .transform((wire) => ({
    code: wire.code,
    expiresAt: wire.expires_at,
  }));

export type PairingCode = z.infer<typeof pairingCodeSchema>;

const deviceViewSchema = z
  .object({
    id: z.string().min(1),
    name: z.string(),
    platform: z.string(),
    created_at: timestampSchema,
    last_seen_at: timestampSchema.nullable(),
    current: z.boolean(),
  })
  .transform((wire) => ({
    id: wire.id,
    name: wire.name,
    platform: wire.platform,
    createdAt: wire.created_at,
    lastSeenAt: wire.last_seen_at,
    current: wire.current,
  }));

export type DeviceView = z.infer<typeof deviceViewSchema>;

export const accountSchema = z
  .object({
    id: z.string().min(1),
    created_at: timestampSchema,
    devices: z.array(deviceViewSchema),
  })
  .transform((wire) => ({
    id: wire.id,
    createdAt: wire.created_at,
    devices: wire.devices,
  }));

export type Account = z.infer<typeof accountSchema>;

export const settingsSchema = z
  .object({
    revision: z.number().int(),
    values: objectSchema,
    updated_at: timestampSchema.nullable().optional(),
  })
  .transform((wire) => ({
    revision: wire.revision,
    values: wire.values,
    updatedAt: wire.updated_at ?? null,
  }));

export type SettingsSync = z.infer<typeof settingsSchema>;

const favoriteKindSchema = z.enum(['track', 'album', 'artist']);

export type FavoriteKind = z.infer<typeof favoriteKindSchema>;

const favoriteSchema = z
  .object({
    kind: favoriteKindSchema,
    item_id: z.string().min(1),
    payload: objectSchema,
    created_at: timestampSchema,
  })
  .transform((wire) => ({
    kind: wire.kind,
    itemId: wire.item_id,
    payload: wire.payload,
    createdAt: wire.created_at,
  }));

export type Favorite = z.infer<typeof favoriteSchema>;

export const favoritesSchema = z
  .object({ items: z.array(favoriteSchema) })
  .transform((wire) => wire.items);

const historyEntrySchema = z
  .object({
    id: z.number().int(),
    payload: objectSchema,
    played_at: timestampSchema,
  })
  .transform((wire) => ({
    id: wire.id,
    payload: wire.payload,
    playedAt: wire.played_at,
  }));

export type HistoryRecord = z.infer<typeof historyEntrySchema>;

export const historySchema = z
  .object({ items: z.array(historyEntrySchema) })
  .transform((wire) => wire.items);

export const historyAppendSchema = z
  .object({ appended: z.number().int().nonnegative() })
  .transform((wire) => wire.appended);

const downloadStatusSchema = z.enum([
  'queued',
  'downloading',
  'complete',
  'failed',
]);

export type DownloadStatus = z.infer<typeof downloadStatusSchema>;

const downloadSchema = z
  .object({
    track_id: z.string().min(1),
    status: downloadStatusSchema,
    payload: objectSchema,
    updated_at: timestampSchema,
  })
  .transform((wire) => ({
    trackId: wire.track_id,
    status: wire.status,
    payload: wire.payload,
    updatedAt: wire.updated_at,
  }));

export type Download = z.infer<typeof downloadSchema>;

export const downloadsSchema = z
  .object({ items: z.array(downloadSchema) })
  .transform((wire) => wire.items);

export const lyricsSchema = z
  .object({
    artist: z.string(),
    title: z.string(),
    source: z.string(),
    payload: objectSchema,
    fetched_at: timestampSchema,
    expires_at: timestampSchema,
  })
  .transform((wire) => ({
    artist: wire.artist,
    title: wire.title,
    source: wire.source,
    payload: wire.payload,
    fetchedAt: wire.fetched_at,
    expiresAt: wire.expires_at,
  }));

export type LyricsRecord = z.infer<typeof lyricsSchema>;

const playlistSummarySchema = z
  .object({
    id: z.string().min(1),
    name: z.string(),
    description: z.string().nullable(),
    revision: z.number().int(),
    updated_at: timestampSchema,
    item_count: z.number().int().nonnegative(),
  })
  .transform((wire) => ({
    id: wire.id,
    name: wire.name,
    description: wire.description,
    revision: wire.revision,
    updatedAt: wire.updated_at,
    itemCount: wire.item_count,
  }));

export type PlaylistSummary = z.infer<typeof playlistSummarySchema>;

export const playlistsSchema = z
  .object({ items: z.array(playlistSummarySchema) })
  .transform((wire) => wire.items);

export const topMappingSchema = z
  .object({
    stream_id: z.string(),
    score: z.number(),
    self_verified: z.boolean().optional(),
  })
  .transform((wire) => ({
    streamId: wire.stream_id,
    score: wire.score,
    selfVerified: wire.self_verified ?? false,
  }));

export type TopMapping = z.infer<typeof topMappingSchema>;

export const resolveMappingResultSchema = z
  .object({
    artist: z.string(),
    title: z.string(),
    source: z.string(),
    stream_id: z.string().optional(),
    score: z.number().optional(),
    self_verified: z.boolean().optional(),
  })
  .transform((wire) => ({
    artist: wire.artist,
    title: wire.title,
    source: wire.source,
    streamId: wire.stream_id,
    score: wire.score,
    selfVerified: wire.self_verified,
  }));

export type ResolveMappingResult = z.infer<typeof resolveMappingResultSchema>;

export const resolveMappingsSchema = z.array(resolveMappingResultSchema);

export const catalogTrackSchema = z
  .object({
    provider: z.string(),
    id: z.string(),
    payload: objectSchema,
    fetched_at: timestampSchema,
    expires_at: timestampSchema,
  })
  .transform((wire) => ({
    provider: wire.provider,
    id: wire.id,
    payload: wire.payload,
    fetchedAt: wire.fetched_at,
    expiresAt: wire.expires_at,
  }));

export type CatalogTrack = z.infer<typeof catalogTrackSchema>;

export const streamHealthSchema = z
  .object({
    provider: z.string(),
    stream_id: z.string(),
    failures: z.number().int(),
    healthy: z.boolean(),
    last_failure_at: timestampSchema.nullable(),
    last_ok_at: timestampSchema.nullable(),
  })
  .transform((wire) => ({
    provider: wire.provider,
    streamId: wire.stream_id,
    failures: wire.failures,
    healthy: wire.healthy,
    lastFailureAt: wire.last_failure_at,
    lastOkAt: wire.last_ok_at,
  }));

export type StreamHealth = z.infer<typeof streamHealthSchema>;

const releaseAssetSchema = z
  .object({
    name: z.string(),
    size: z.number().optional(),
    browser_download_url: z.string().optional(),
  })
  .passthrough();

export const latestReleaseSchema = z
  .object({
    version: z.string(),
    tag: z.string(),
    published_at: timestampSchema.nullable().optional(),
    apk: releaseAssetSchema.nullable(),
    sha256: releaseAssetSchema.nullable(),
    manifest: releaseAssetSchema.nullable(),
  })
  .transform((wire) => ({
    version: wire.version,
    tag: wire.tag,
    publishedAt: wire.published_at ?? null,
    apk: wire.apk,
    sha256: wire.sha256,
    manifest: wire.manifest,
  }));

export type LatestRelease = z.infer<typeof latestReleaseSchema>;

export const desktopReleaseAssetSchema = z
  .object({
    name: z.string().nullable().optional(),
    url: z.string().nullable().optional(),
    browser_download_url: z.string().nullable().optional(),
    size: z.number().nullable().optional(),
    sha256: z.string().nullable().optional(),
    platform: z.string().nullable().optional(),
    arch: z.string().nullable().optional(),
    architecture: z.string().nullable().optional(),
  })
  .passthrough()
  .transform((wire) => ({
    name: wire.name ?? '',
    url: wire.url ?? wire.browser_download_url ?? '',
    size: wire.size ?? null,
    sha256: wire.sha256 ?? null,
    platform: wire.platform ?? null,
    arch: wire.arch ?? wire.architecture ?? null,
  }));

export type DesktopReleaseAsset = z.infer<typeof desktopReleaseAssetSchema>;

export const desktopReleaseSchema = z
  .object({
    version: z.string().nullable().optional(),
    tag: z.string().nullable().optional(),
    prerelease: z.boolean().nullable().optional(),
    published_at: z.string().nullable().optional(),
    download: desktopReleaseAssetSchema.nullable().optional(),
    assets: z.array(desktopReleaseAssetSchema).nullable().optional(),
    checksums: z.unknown().optional(),
  })
  .passthrough()
  .transform((wire) => ({
    version: wire.version ?? '',
    tag: wire.tag ?? '',
    prerelease: wire.prerelease ?? false,
    publishedAt: wire.published_at ?? null,
    download: wire.download ?? null,
    assets: wire.assets ?? [],
    checksums: wire.checksums ?? null,
  }));

export type DesktopRelease = z.infer<typeof desktopReleaseSchema>;
