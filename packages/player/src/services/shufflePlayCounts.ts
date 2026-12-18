import shuffle from 'lodash-es/shuffle';

import type { QueueItem } from '@nuclearplayer/model';

import type { ShufflePick } from '../stores/queue/shuffleMode';
import { weightedShufflePick } from '../stores/queue/shuffleMode';
import {
  normalizeTrackKey,
  sequenceShuffle,
} from '../stores/queue/shuffleSequencing';
import { eventBus } from './eventBus';
import { Logger } from './logger';
import { playbackSettings } from './playbackSettings';
import { commands, type TimeRange } from './tauri/bindings';

const ALL_TIME_RANGE: TimeRange = { from: 0, to: 4102444800000 }; // year 2100
const TOP_TRACKS_LIMIT = 500;
const RECENT_HISTORY_LIMIT = 30;

export const trackPlayKey = (title: string, artists: string[]): string =>
  normalizeTrackKey(title, artists);

let cachedPlayCounts: Map<string, number> | null = null;
let recentPlayedKeys = new Set<string>();
let refreshPromise: Promise<void> | null = null;

export const refreshTrackPlayCounts = async (): Promise<void> => {
  if (refreshPromise) {
    return refreshPromise;
  }
  refreshPromise = Promise.allSettled([
    Promise.resolve().then(() =>
      commands.historyTopTracks(ALL_TIME_RANGE, TOP_TRACKS_LIMIT),
    ),
    Promise.resolve().then(() =>
      commands.historyFetch({
        limit: RECENT_HISTORY_LIMIT,
        offset: 0,
      }),
    ),
  ])
    .then(([topResult, recentResult]) => {
      if (topResult.status === 'fulfilled' && Array.isArray(topResult.value)) {
        const playCounts = new Map<string, number>();
        for (const entry of topResult.value) {
          playCounts.set(trackPlayKey(entry.title, entry.artists), entry.plays);
        }
        cachedPlayCounts = playCounts;
      } else if (topResult.status === 'rejected') {
        Logger.playback.error(
          `Failed to load play counts for shuffle modes: ${topResult.reason}`,
        );
      }

      if (recentResult.status === 'fulfilled') {
        const recent = new Set<string>();
        for (const entry of recentResult.value?.items ?? []) {
          if (
            typeof entry?.title === 'string' &&
            Array.isArray(entry.artists)
          ) {
            recent.add(trackPlayKey(entry.title, entry.artists));
          }
        }
        recentPlayedKeys = recent;
      } else {
        recentPlayedKeys = new Set();
      }
    })
    .finally(() => {
      refreshPromise = null;
    });
  return refreshPromise;
};

export const cachedTrackPlayCounts = (): Map<string, number> =>
  cachedPlayCounts ?? new Map();

export const cachedRecentTrackKeys = (): ReadonlySet<string> =>
  recentPlayedKeys;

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
 * Returns a pick for the queue's remaining items. Random mode keeps the base
 * uniform shuffle; the weighted modes blend play counts. Every mode then runs
 * through the same sequencing pass so adjacency, recent plays and Smart
 * Shuffle mixing apply consistently.
 */
export const shufflePickForItems = (
  items: QueueItem[],
  previousItemId?: string | null,
): ShufflePick => {
  const mode = playbackSettings.shuffleMode;
  const basePick: ShufflePick =
    mode === 'random'
      ? (itemIds) => shuffle(itemIds)
      : weightedShufflePick(
          queueItemPlayCounts(items, cachedTrackPlayCounts()),
          mode,
        );
  const recentKeys = cachedRecentTrackKeys();
  return (itemIds) =>
    sequenceShuffle(basePick(itemIds), items, {
      previousId: previousItemId,
      recentKeys,
      interleaveSmart: mode === 'smart',
    });
};

// Keeps the cached counts fresh enough for pick sites that cannot await a
// refresh (the repeat-all wrap and shuffling added tracks in).
eventBus.on('trackStarted', () => refreshTrackPlayCounts());
