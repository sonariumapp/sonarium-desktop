import type { QueueItem } from '@nuclearplayer/model';

import type { ShufflePick } from '../stores/queue/shuffleMode';
import { weightedShufflePick } from '../stores/queue/shuffleMode';
import { eventBus } from './eventBus';
import { Logger } from './logger';
import { playbackSettings } from './playbackSettings';
import { commands, type TimeRange } from './tauri/bindings';

const ALL_TIME_RANGE: TimeRange = { from: 0, to: 4102444800000 }; // year 2100
const TOP_TRACKS_LIMIT = 500;

export const trackPlayKey = (title: string, artists: string[]): string =>
  `${title.toLowerCase()}:${artists.map((artist) => artist.toLowerCase()).join(',')}`;

let cachedPlayCounts: Map<string, number> | null = null;
let refreshPromise: Promise<void> | null = null;

export const refreshTrackPlayCounts = async (): Promise<void> => {
  if (refreshPromise) {
    return refreshPromise;
  }
  refreshPromise = Promise.resolve()
    .then(() => commands.historyTopTracks(ALL_TIME_RANGE, TOP_TRACKS_LIMIT))
    .then((topTracks) => {
      const playCounts = new Map<string, number>();
      for (const entry of topTracks) {
        playCounts.set(trackPlayKey(entry.title, entry.artists), entry.plays);
      }
      cachedPlayCounts = playCounts;
    })
    .catch((error) => {
      Logger.playback.error(
        `Failed to load play counts for shuffle modes: ${error}`,
      );
    })
    .finally(() => {
      refreshPromise = null;
    });
  return refreshPromise;
};

export const cachedTrackPlayCounts = (): Map<string, number> =>
  cachedPlayCounts ?? new Map();

export const queueItemPlayCounts = (
  items: QueueItem[],
  trackPlayCounts: Map<string, number>,
): Map<string, number> => {
  const playCounts = new Map<string, number>();
  for (const item of items) {
    playCounts.set(
      item.id,
      trackPlayCounts.get(
        trackPlayKey(
          item.track.title,
          item.track.artists.map((artist) => artist.name),
        ),
      ) ?? 0,
    );
  }
  return playCounts;
};

/**
 * Returns a weighted pick for the queue's remaining items, or undefined when
 * the current mode is plain random and the default shuffle applies.
 */
export const shufflePickForItems = (
  items: QueueItem[],
): ShufflePick | undefined => {
  const mode = playbackSettings.shuffleMode;
  if (mode === 'random') {
    return undefined;
  }
  return weightedShufflePick(
    queueItemPlayCounts(items, cachedTrackPlayCounts()),
    mode,
  );
};

// Keeps the cached counts fresh enough for pick sites that cannot await a
// refresh (the repeat-all wrap and shuffling added tracks in).
eventBus.on('trackStarted', () => refreshTrackPlayCounts());
