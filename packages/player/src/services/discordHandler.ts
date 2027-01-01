import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';

import type { SoundStatus } from '@nuclearplayer/hifi';
import { formatArtistNames, type Track } from '@nuclearplayer/model';

import { useQueueStore } from '../stores/queue/queueStore';
import { getSetting, useSettingsStore } from '../stores/settingsStore';
import { useSoundStore } from '../stores/soundStore';
import { errorMessage } from '../utils/errorMessage';
import { Logger } from './logger';

const DISCORD_ENABLED_SETTING = 'core.integrations.discord.enabled';

type DiscordPresenceButton = {
  label: string;
  url: string;
};

type TrackPresence = {
  title: string;
  artist: string;
  album?: string;
  artworkUrl?: string;
  trackUrl?: string;
  artistUrl?: string;
  albumUrl?: string;
  buttons?: DiscordPresenceButton[];
  startTimestamp?: number;
  endTimestamp?: number;
};

const MAX_TEXT_LENGTH = 128;
const MAX_BUTTON_LABEL_LENGTH = 32;
const MAX_FIELD_URL_LENGTH = 256;
const MAX_BUTTON_URL_LENGTH = 512;
const MAX_BUTTONS = 2;
const SEEK_TOLERANCE_SECONDS = 3;

const compactText = (value: string): string =>
  value.replace(/\s+/g, ' ').trim();

const fitText = (value: string, maxLength: number): string => {
  const chars = Array.from(value);
  if (chars.length <= maxLength) {
    return value;
  }
  if (maxLength <= 1) {
    return maxLength === 1 ? '…' : '';
  }
  return `${chars
    .slice(0, maxLength - 1)
    .join('')
    .trimEnd()}…`;
};

const validHttpUrl = (
  value: unknown,
  maxLength: number,
): string | undefined => {
  if (typeof value !== 'string') {
    return undefined;
  }
  const text = value.trim();
  if (!text || Array.from(text).length > maxLength) {
    return undefined;
  }
  if (/\s/.test(text) || /[\u0000-\u001f\u007f-\u009f]/.test(text)) {
    return undefined;
  }
  let parsed: URL;
  try {
    parsed = new URL(text);
  } catch {
    return undefined;
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    return undefined;
  }
  return text;
};

const normalizeButtons = (
  buttons: DiscordPresenceButton[] | undefined,
): DiscordPresenceButton[] | undefined => {
  if (!Array.isArray(buttons)) {
    return undefined;
  }
  const result: DiscordPresenceButton[] = [];
  for (const button of buttons) {
    if (result.length >= MAX_BUTTONS) {
      break;
    }
    if (!button || typeof button !== 'object') {
      continue;
    }
    const label = fitText(
      compactText(typeof button.label === 'string' ? button.label : ''),
      MAX_BUTTON_LABEL_LENGTH,
    );
    const url = validHttpUrl(button.url, MAX_BUTTON_URL_LENGTH);
    if (!label || !url) {
      continue;
    }
    if (result.some((item) => item.label === label && item.url === url)) {
      continue;
    }
    result.push({ label, url });
  }
  return result.length > 0 ? result : undefined;
};

const searchLinks = (track: Track) => {
  const artist = compactText(formatArtistNames(track.artists));
  const album = compactText(track.album?.title ?? '');
  const title = compactText(track.title ?? '');
  const quoted = (field: string, value: string) =>
    `${field}:${JSON.stringify(value)}`;
  const fit = (url: string | undefined) =>
    url ? validHttpUrl(url, MAX_FIELD_URL_LENGTH) : undefined;
  const artistUrl = artist
    ? fit(
        `https://musicbrainz.org/search?query=${encodeURIComponent(
          quoted('artist', artist),
        )}&type=artist`,
      )
    : undefined;
  const albumQuery =
    album && artist
      ? `${quoted('release', album)} AND ${quoted('artist', artist)}`
      : album
        ? quoted('release', album)
        : '';
  const albumUrl = albumQuery
    ? fit(
        `https://musicbrainz.org/search?query=${encodeURIComponent(
          albumQuery,
        )}&type=release`,
      )
    : undefined;
  const recordingQuery =
    title && artist
      ? `${quoted('recording', title)} AND ${quoted('artist', artist)}`
      : title
        ? quoted('recording', title)
        : '';
  const recordingUrl = recordingQuery
    ? fit(
        `https://musicbrainz.org/search?query=${encodeURIComponent(
          recordingQuery,
        )}&type=recording`,
      )
    : undefined;
  return {
    ...(artistUrl ? { artistUrl } : {}),
    ...(albumUrl ? { albumUrl } : {}),
    ...((albumUrl ?? recordingUrl)
      ? { trackUrl: albumUrl ?? recordingUrl }
      : {}),
  };
};

let discordAvailable = true;

const onDiscordUnavailable = (err: unknown) => {
  if (!discordAvailable) {
    return;
  }
  discordAvailable = false;
  Logger.discord.warn(
    `Discord unavailable, will keep retrying in the background: ${errorMessage(err)}`,
  );
};

const onDiscordAvailable = () => {
  if (discordAvailable) {
    return;
  }
  discordAvailable = true;
  Logger.discord.info('Discord presence restored');
};

const connect = () => invoke('discord_connect');
const disconnect = () => invoke('discord_disconnect');
const setActivity = async (track: TrackPresence) => {
  const reconnected = await invoke<boolean>('discord_set_activity', { track });
  onDiscordAvailable();
  if (reconnected) {
    toast.info('Reconnected to Discord');
  }
};
const clearActivity = () => invoke<boolean>('discord_clear_activity');

const isEnabled = () => getSetting(DISCORD_ENABLED_SETTING);

const playbackTimestamps = (seek: number, duration: number) => {
  const nowSeconds = Math.floor(Date.now() / 1000);
  const positionSeconds =
    Number.isFinite(seek) && seek > 0 ? Math.floor(seek) : 0;
  const durationSeconds =
    Number.isFinite(duration) && duration > 0 ? Math.floor(duration) : 0;
  const startTimestamp = nowSeconds - positionSeconds;
  if (startTimestamp <= 0) {
    return {};
  }
  if (durationSeconds > 0) {
    const endTimestamp = startTimestamp + durationSeconds;
    if (endTimestamp > startTimestamp) {
      return { startTimestamp, endTimestamp };
    }
  }
  return { startTimestamp };
};

const buildPresence = (
  track: Track,
  status: SoundStatus,
  seek: number,
  duration: number,
): TrackPresence => {
  const title =
    fitText(compactText(track.title ?? '') || 'Unknown track', MAX_TEXT_LENGTH);
  const artist = fitText(
    compactText(formatArtistNames(track.artists)) || 'Unknown artist',
    MAX_TEXT_LENGTH,
  );
  const album = fitText(
    compactText(track.album?.title ?? ''),
    MAX_TEXT_LENGTH,
  );
  const artworkUrl = validHttpUrl(
    track.artwork?.items?.[0]?.url,
    MAX_BUTTON_URL_LENGTH,
  );
  return {
    title,
    artist,
    ...(album ? { album } : {}),
    ...(artworkUrl ? { artworkUrl } : {}),
    ...searchLinks(track),
    ...(status === 'playing' ? playbackTimestamps(seek, duration) : {}),
  };
};

const samePresence = (a: TrackPresence, b: TrackPresence): boolean => {
  if (
    a.title !== b.title ||
    a.artist !== b.artist ||
    (a.album ?? '') !== (b.album ?? '') ||
    (a.artworkUrl ?? '') !== (b.artworkUrl ?? '') ||
    (a.trackUrl ?? '') !== (b.trackUrl ?? '') ||
    (a.artistUrl ?? '') !== (b.artistUrl ?? '') ||
    (a.albumUrl ?? '') !== (b.albumUrl ?? '') ||
    JSON.stringify(a.buttons ?? []) !== JSON.stringify(b.buttons ?? [])
  ) {
    return false;
  }
  const closeTimestamp = (left?: number, right?: number): boolean => {
    if (left === undefined || right === undefined) {
      return left === right;
    }
    return Math.abs(left - right) <= SEEK_TOLERANCE_SECONDS;
  };
  return (
    closeTimestamp(a.startTimestamp, b.startTimestamp) &&
    closeTimestamp(a.endTimestamp, b.endTimestamp)
  );
};

let lastPresence: TrackPresence | undefined;

const updatePresence = () => {
  if (!isEnabled()) {
    return;
  }

  const currentItem = useQueueStore.getState().getCurrentItem();
  const { status, seek, duration } = useSoundStore.getState();

  if (!currentItem || status === 'stopped') {
    lastPresence = undefined;
    clearActivity().catch(() => {});
    return;
  }

  const rawPresence = buildPresence(
    currentItem.track,
    status,
    seek,
    duration,
  );
  const buttons = normalizeButtons(rawPresence.buttons);
  const presence: TrackPresence = buttons
    ? { ...rawPresence, buttons }
    : rawPresence;

  if (
    discordAvailable &&
    lastPresence &&
    samePresence(lastPresence, presence)
  ) {
    return;
  }
  setActivity(presence)
    .then(() => {
      lastPresence = presence;
    })
    .catch((err) => {
      lastPresence = undefined;
      onDiscordUnavailable(err);
    });
};

const watchPlayback = () => {
  let previousItemId: string | undefined;
  let previousStatus: SoundStatus = 'stopped';

  useQueueStore.subscribe((state) => {
    const currentItem = state.getCurrentItem();
    if (currentItem?.id !== previousItemId) {
      previousItemId = currentItem?.id;
      updatePresence();
    }
  });

  let previousDuration = 0;

  useSoundStore.subscribe((state) => {
    const statusChanged = state.status !== previousStatus;
    const durationBecameAvailable =
      previousDuration === 0 && state.duration > 0;

    if (statusChanged || durationBecameAvailable) {
      previousStatus = state.status;
      previousDuration = state.duration;
      updatePresence();
    }
  });
};

const watchSettings = () => {
  let previouslyEnabled = getSetting(DISCORD_ENABLED_SETTING);

  useSettingsStore.subscribe((state) => {
    const enabled = state.getValue(DISCORD_ENABLED_SETTING);
    if (enabled === previouslyEnabled) {
      return;
    }
    previouslyEnabled = enabled;

    lastPresence = undefined;
    if (enabled) {
      connect()
        .then(() => updatePresence())
        .catch((err) => onDiscordUnavailable(err));
    } else {
      disconnect().catch((err) =>
        Logger.discord.error(
          `Failed to disconnect from Discord: ${errorMessage(err)}`,
        ),
      );
    }
  });
};

const HEARTBEAT_INTERVAL_MS = 5_000;

const startHeartbeat = () =>
  setInterval(() => {
    if (!isEnabled()) {
      return;
    }
    const currentItem = useQueueStore.getState().getCurrentItem();
    const { status } = useSoundStore.getState();
    if (!currentItem || status === 'stopped') {
      return;
    }
    // Re-reads playback and reconnects when Discord was closed or reopened.
    updatePresence();
  }, HEARTBEAT_INTERVAL_MS);

export const initDiscordHandler = () => {
  watchSettings();
  watchPlayback();
  startHeartbeat();

  if (getSetting(DISCORD_ENABLED_SETTING)) {
    connect().catch((err) => onDiscordUnavailable(err));
  }
};
