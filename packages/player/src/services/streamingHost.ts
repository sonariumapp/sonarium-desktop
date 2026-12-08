import type { StreamCandidate, Track } from '@nuclearplayer/model';
import type {
  StreamingHost,
  StreamingProvider,
  StreamResolutionResult,
} from '@nuclearplayer/plugin-sdk';

import { getSetting, useSettingsStore } from '../stores/settingsStore';
import { errorMessage } from '../utils/errorMessage';
import { Logger } from './logger';
import { providersHost } from './providersHost';

const CANDIDATES_CACHE_TTL_MS = 5 * 60 * 1000;
const CANDIDATES_CACHE_MAX_ENTRIES = 64;
const RETRY_JITTER_MAX_MS = 250;

type CandidateCacheEntry = {
  result: StreamResolutionResult;
  expiresAt: number;
};

const candidateCache = new Map<string, CandidateCacheEntry>();
const pendingCandidateRequests = new Map<
  string,
  Promise<StreamResolutionResult>
>();
const pendingStreamRequests = new Map<
  string,
  Promise<StreamCandidate | undefined>
>();

const pruneCandidateCache = (): void => {
  if (candidateCache.size <= CANDIDATES_CACHE_MAX_ENTRIES) {
    return;
  }

  const now = Date.now();
  for (const [key, entry] of candidateCache) {
    if (entry.expiresAt <= now) {
      candidateCache.delete(key);
    }
  }

  while (candidateCache.size > CANDIDATES_CACHE_MAX_ENTRIES) {
    const oldestKey = candidateCache.keys().next().value;
    if (oldestKey === undefined) {
      break;
    }
    candidateCache.delete(oldestKey);
  }
};

export const clearStreamingHostCaches = (): void => {
  candidateCache.clear();
  pendingCandidateRequests.clear();
  pendingStreamRequests.clear();
};

const normalizeCachePart = (value: string | undefined): string =>
  (value ?? '')
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/\s+/g, ' ')
    .trim();

const candidatesCacheKey = (providerId: string, track: Track): string =>
  [
    providerId,
    normalizeCachePart(track.artists[0]?.name),
    normalizeCachePart(track.title),
    normalizeCachePart(track.album?.title),
    track.durationMs === undefined ? '' : String(track.durationMs),
  ].join('|');

const coalesce = <T>(
  inFlight: Map<string, Promise<T>>,
  key: string,
  task: () => Promise<T>,
): Promise<T> => {
  const existing = inFlight.get(key);
  if (existing) {
    return existing;
  }

  const promise = (async () => {
    try {
      return await task();
    } finally {
      inFlight.delete(key);
    }
  })();
  inFlight.set(key, promise);
  return promise;
};

const getActiveStreamingProvider = (): StreamingProvider | undefined =>
  providersHost.get<StreamingProvider>(
    providersHost.getActive('streaming'),
    'streaming',
  ) ??
  providersHost.get<StreamingProvider>('youtube', 'streaming') ??
  (providersHost.list('streaming')[0] as StreamingProvider | undefined);

export const hasActiveStreamingProvider = (): boolean =>
  Boolean(getActiveStreamingProvider());

export const isStreamExpired = (candidate: StreamCandidate): boolean => {
  const url = candidate.stream?.url;
  if (url) {
    const match = /[?&]expire=(\d+)/.exec(url);
    if (match) {
      const expireMs = Number.parseInt(match[1], 10) * 1000;
      if (Number.isFinite(expireMs) && Date.now() >= expireMs - 60_000) {
        return true;
      }
    }
  }

  if (!candidate.lastResolvedAtIso) {
    return false;
  }

  const expiryMs =
    (getSetting('core.playback.streamExpiryMs') as number) ??
    (getSetting('playback.streamExpiryMs') as number) ??
    30 * 60 * 1000;
  const resolvedAt = new Date(candidate.lastResolvedAtIso).getTime();

  return Date.now() - resolvedAt > expiryMs;
};

export const hasFreshStream = (candidate: StreamCandidate): boolean =>
  Boolean(candidate.stream) &&
  Boolean(candidate.lastResolvedAtIso) &&
  !isStreamExpired(candidate);

const sleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms));

const withRetry = async <T>(
  fn: () => Promise<T>,
  maxAttempts: number,
  baseDelayMs = 500,
): Promise<T> => {
  for (let attempt = 0; attempt < maxAttempts; attempt++) {
    try {
      return await fn();
    } catch (error) {
      if (attempt === maxAttempts - 1) {
        throw error;
      }
      const jitterMs = Math.floor(Math.random() * RETRY_JITTER_MAX_MS);
      await sleep(baseDelayMs * 2 ** attempt + jitterMs);
    }
  }
  throw new Error('Unreachable');
};

export const createStreamingHost = (): StreamingHost => ({
  resolveCandidatesForTrack: async (track: Track) => {
    const provider = getActiveStreamingProvider();

    if (!provider) {
      Logger.streaming.warn('No streaming provider available');
      return {
        success: false,
        error: 'No streaming provider available',
      };
    }

    const cacheKey = candidatesCacheKey(provider.id, track);
    const cached = candidateCache.get(cacheKey);
    if (cached) {
      if (cached.expiresAt > Date.now()) {
        return cached.result;
      }
      candidateCache.delete(cacheKey);
    }

    return coalesce(
      pendingCandidateRequests,
      cacheKey,
      async (): Promise<StreamResolutionResult> => {
        try {
          // Temporarily provide both methods to avoid breaking existing providers until we have autoupdate for plugins
          const candidates = provider.searchForTrackV2
            ? await provider.searchForTrackV2(track)
            : await provider.searchForTrack(
                track.artists[0]?.name ?? 'Unknown Artist',
                track.title,
                track.album?.title,
              );

          const result: StreamResolutionResult = {
            success: true,
            candidates,
          };
          candidateCache.set(cacheKey, {
            result,
            expiresAt: Date.now() + CANDIDATES_CACHE_TTL_MS,
          });
          pruneCandidateCache();
          return result;
        } catch (error) {
          Logger.streaming.error(
            `resolveCandidatesForTrack error: ${errorMessage(error)}`,
          );
          const message = errorMessage(error);
          return {
            success: false,
            error: `Failed to resolve candidates: ${message}`,
          };
        }
      },
    );
  },

  resolveStreamForCandidate: async (candidate: StreamCandidate) => {
    const provider =
      (candidate.source?.provider
        ? providersHost.get<StreamingProvider>(
            candidate.source.provider,
            'streaming',
          )
        : undefined) ?? getActiveStreamingProvider();

    if (!provider) {
      Logger.streaming.warn('No provider for stream resolution');
      return undefined;
    }

    if (candidate.failed) {
      Logger.streaming.warn('Candidate already marked as failed');
      return candidate;
    }

    if (hasFreshStream(candidate)) {
      return candidate;
    }

    const cacheKey = `${provider.id}:${candidate.id}`;

    return coalesce(pendingStreamRequests, cacheKey, async () => {
      const retries =
        (useSettingsStore
          .getState()
          .getValue('playback.streamResolutionRetries') as number) ?? 3;

      try {
        // Temporarily provide both methods to avoid breaking existing providers until we have autoupdate for plugins
        const stream = await withRetry(
          () =>
            provider.getStreamUrlV2
              ? provider.getStreamUrlV2(candidate)
              : provider.getStreamUrl(candidate.id),
          retries,
        );

        return {
          ...candidate,
          stream,
          lastResolvedAtIso: new Date().toISOString(),
          failed: false,
        };
      } catch (error) {
        Logger.streaming.error(`getStreamUrl failed: ${errorMessage(error)}`);
        return {
          ...candidate,
          failed: true,
          stream: undefined,
        };
      }
    });
  },
});

export const streamingHost = createStreamingHost();

/**
 * Queries ALL installed streaming providers (e.g., YouTube, SoundCloud, Bandcamp, etc.)
 * and returns a deduplicated list of every available stream candidate for the track.
 */
export const resolveAllProviderCandidates = async (
  track: Track,
  timeoutMs = 8_000,
): Promise<StreamCandidate[]> => {
  const providers = providersHost.list('streaming') as StreamingProvider[];
  if (providers.length === 0) {
    return [];
  }

  const withTimeout = <T>(
    promise: Promise<T>,
    providerId: string,
  ): Promise<T> => {
    let timerId: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<never>((_, reject) => {
      timerId = setTimeout(() => {
        reject(
          new Error(`Provider ${providerId} timed out after ${timeoutMs}ms`),
        );
      }, timeoutMs);
    });
    return Promise.race([promise, timeout]).finally(() => {
      if (timerId !== undefined) {
        clearTimeout(timerId);
      }
    });
  };

  const results = await Promise.allSettled(
    providers.map(async (provider) => {
      const searchPromise = provider.searchForTrackV2
        ? provider.searchForTrackV2(track)
        : provider.searchForTrack(
            track.artists[0]?.name ?? 'Unknown Artist',
            track.title,
            track.album?.title,
          );
      const list = await withTimeout(searchPromise, provider.id);
      return list.map((c) => ({
        ...c,
        source: c.source?.provider
          ? c.source
          : { provider: provider.id, id: c.id },
      }));
    }),
  );

  const seen = new Set<string>();
  const merged: StreamCandidate[] = [];
  for (const res of results) {
    if (res.status !== 'fulfilled') {
      continue;
    }
    for (const c of res.value) {
      const key = `${c.source?.provider ?? 'default'}:${c.id}`;
      if (seen.has(key)) {
        continue;
      }
      seen.add(key);
      merged.push(c);
    }
  }
  return merged;
};
