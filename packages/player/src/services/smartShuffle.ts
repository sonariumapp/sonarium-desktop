import type { QueueItem, Track } from '@nuclearplayer/model';

import { trackIdentityKey } from '../stores/queue/shuffleSequencing';
import { useSettingsStore } from '../stores/settingsStore';
import { discoveryHost } from './discoveryHost';
import { Logger } from './logger';
import { playbackSettings } from './playbackSettings';
import { providersHost } from './providersHost';

const CONTEXT_SIZE = 10;

let fillToken = 0;
let fillInFlight: Promise<void> | null = null;

/** User tracks stay at least two thirds of a Smart Shuffle queue. */
export const smartRecommendationCapacity = (items: QueueItem[]): number => {
  const ownCount = items.filter((item) => item.origin !== 'smart').length;
  const smartCount = items.length - ownCount;
  return Math.max(0, Math.floor(ownCount / 2) - smartCount);
};

export const selectSmartRecommendationTracks = (
  existingTracks: Track[],
  candidates: Track[],
  limit: number,
): Track[] => {
  if (limit <= 0) {
    return [];
  }
  const seenKeys = new Set(existingTracks.map(trackIdentityKey));
  const selected: Track[] = [];
  for (const candidate of candidates) {
    if (selected.length >= limit) {
      break;
    }
    if (!candidate?.title?.trim() || !candidate.artists?.length) {
      continue;
    }
    const key = trackIdentityKey(candidate);
    if (seenKeys.has(key)) {
      continue;
    }
    seenKeys.add(key);
    selected.push(candidate);
  }
  return selected;
};

/**
 * Reuses the discovery provider when one is active, then falls back to the
 * recommendations already built by the personalized feed.
 */
export const collectSmartRecommendations = async (
  contextTracks: Track[],
  limit: number,
): Promise<Track[]> => {
  if (limit <= 0 || contextTracks.length === 0) {
    return [];
  }

  const activeDiscoveryId = providersHost.getActive('discovery');
  if (activeDiscoveryId && providersHost.get(activeDiscoveryId, 'discovery')) {
    try {
      const variety =
        (useSettingsStore
          .getState()
          .getValue('core.playback.discoveryVariety') as number) ?? 0.5;
      const recommendations = await discoveryHost.getRecommendations(
        contextTracks,
        { variety, limit: Math.max(limit * 2, 5) },
        activeDiscoveryId,
      );
      if (recommendations.length > 0) {
        return recommendations;
      }
    } catch (error) {
      Logger.discovery.warn(
        `Smart Shuffle discovery provider failed, falling back to the personalized feed: ${String(error)}`,
      );
    }
  }

  const { usePersonalizedFeedStore } = await import('./personalizedFeed');
  const feedState = usePersonalizedFeedStore.getState();
  if (!feedState.feed?.recommendedTracks.length && !feedState.loading) {
    await feedState.refreshFeed();
  }
  const recommended =
    usePersonalizedFeedStore.getState().feed?.recommendedTracks ?? [];
  return recommended.map((item) => item.track);
};

export const cancelSmartShuffleFill = (): void => {
  fillToken += 1;
  fillInFlight = null;
};

const runSmartShuffleFill = async (token: number): Promise<void> => {
  if (
    !playbackSettings.shuffleEnabled ||
    playbackSettings.shuffleMode !== 'smart'
  ) {
    return;
  }
  const { useQueueStore } = await import('../stores/queue/queueStore');
  const state = useQueueStore.getState();
  const capacity = smartRecommendationCapacity(state.items);
  if (capacity <= 0) {
    return;
  }

  const contextTracks = state.items
    .slice(-CONTEXT_SIZE)
    .map((item) => item.track);
  const existingTracks = state.items.map((item) => item.track);

  let recommendations: Track[];
  try {
    recommendations = await collectSmartRecommendations(
      contextTracks,
      capacity,
    );
  } catch (error) {
    Logger.discovery.warn(
      `Smart Shuffle recommendations unavailable: ${String(error)}`,
    );
    return;
  }
  if (
    token !== fillToken ||
    !playbackSettings.shuffleEnabled ||
    playbackSettings.shuffleMode !== 'smart'
  ) {
    return;
  }

  const tracks = selectSmartRecommendationTracks(
    existingTracks,
    recommendations,
    capacity,
  );
  if (tracks.length === 0) {
    return;
  }
  useQueueStore.getState().addSmartRecommendations(tracks);
};

/**
 * Adds related/recommended tracks to the queue while Smart Shuffle is active.
 * Cancelled by shuffle off or mode changes through [cancelSmartShuffleFill].
 */
export const fillSmartShuffleQueue = (): Promise<void> => {
  if (
    !playbackSettings.shuffleEnabled ||
    playbackSettings.shuffleMode !== 'smart'
  ) {
    return Promise.resolve();
  }
  if (fillInFlight) {
    return fillInFlight;
  }
  const token = ++fillToken;
  const promise = runSmartShuffleFill(token).finally(() => {
    if (fillInFlight === promise) {
      fillInFlight = null;
    }
  });
  fillInFlight = promise;
  return promise;
};
