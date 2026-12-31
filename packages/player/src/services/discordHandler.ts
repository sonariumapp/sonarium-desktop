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

type TrackPresence = {
  title: string;
  artist: string;
  album?: string;
  artworkUrl?: string;
  trackUrl?: string;
  artistUrl?: string;
  albumUrl?: string;
  startTimestamp?: number;
  endTimestamp?: number;
};

const MAX_FIELD_URL_LENGTH = 256;

const searchLinks = (track: Track) => {
  const artist = formatArtistNames(track.artists).replace(/\s+/g, ' ').trim();
  const album = (track.album?.title ?? '').replace(/\s+/g, ' ').trim();
  const title = (track.title ?? '').replace(/\s+/g, ' ').trim();
  const quoted = (field: string, value: string) =>
    `${field}:${JSON.stringify(value)}`;
  const fit = (url: string | undefined) =>
    url && url.length <= MAX_FIELD_URL_LENGTH ? url : undefined;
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

  return {
    startTimestamp: nowSeconds - Math.floor(seek),
    endTimestamp: nowSeconds + Math.floor(duration - seek),
  };
};

const buildPresence = (
  track: Track,
  status: SoundStatus,
  seek: number,
  duration: number,
): TrackPresence => ({
  title: track.title,
  artist: formatArtistNames(track.artists),
  album: track.album?.title,
  artworkUrl: track.artwork?.items[0]?.url,
  ...searchLinks(track),
  ...(status === 'playing' ? playbackTimestamps(seek, duration) : {}),
});

const updatePresence = () => {
  if (!isEnabled()) {
    return;
  }

  const currentItem = useQueueStore.getState().getCurrentItem();
  const { status, seek, duration } = useSoundStore.getState();

  if (!currentItem || status === 'stopped') {
    clearActivity().catch(() => {});
    return;
  }

  const presence = buildPresence(currentItem.track, status, seek, duration);
  setActivity(presence).catch((err) => onDiscordUnavailable(err));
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
