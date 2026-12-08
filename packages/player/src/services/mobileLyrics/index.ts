import type { Track } from '@nuclearplayer/model';

import { Logger } from '../logger';
import { parseLrc, stripLrcTimestamps } from './lrc';
import { buildLyricsTarget } from './metadata';
import {
  fetchMobileLyricsProvider,
  MOBILE_LYRICS_PROVIDERS,
} from './providers';
import type {
  MobileLyricsFetchOptions,
  MobileLyricsResult,
  MobileLyricsSource,
} from './types';

export * from './lrc';
export * from './metadata';
export * from './providers';
export * from './types';

class BoundedCache<T> {
  private map = new Map<string, T>();

  constructor(private readonly limit: number) {}

  get(key: string): T | undefined {
    if (!this.map.has(key)) {
      return undefined;
    }
    const value = this.map.get(key) as T;
    this.map.delete(key);
    this.map.set(key, value);
    return value;
  }

  set(key: string, value: T): void {
    if (this.map.has(key)) {
      this.map.delete(key);
    }
    this.map.set(key, value);
    while (this.map.size > this.limit) {
      const oldest = this.map.keys().next().value;
      if (oldest === undefined) {
        break;
      }
      this.map.delete(oldest);
    }
  }

  clear(): void {
    this.map.clear();
  }
}

const lyricsCache = new BoundedCache<MobileLyricsResult>(80);

export const clearMobileLyricsCache = (): void => {
  lyricsCache.clear();
};

export const getMobileLyricsCacheKey = (track: Track): string => {
  const target = buildLyricsTarget(track);
  return `${target.artist}::${target.title}`.toLowerCase();
};

const toResult = (
  source: string,
  text: string,
  synced: boolean,
  instrumental = false,
): MobileLyricsResult => ({
  source,
  synced,
  instrumental,
  lines: synced && !instrumental ? parseLrc(text) : [],
  plainText: instrumental
    ? ''
    : synced
      ? stripLrcTimestamps(text)
      : text.trim(),
  raw: instrumental ? '' : text,
});

const isAbortError = (error: unknown): boolean =>
  error instanceof DOMException && error.name === 'AbortError';

const normalizeProviderOrder = (
  mainProvider: MobileLyricsSource | 'nuclear' | undefined,
  fallbackProvider: MobileLyricsSource | 'none' | undefined,
): MobileLyricsSource[] => {
  const ordered: MobileLyricsSource[] = [];
  const push = (id: string | undefined) => {
    if (!id || id === 'none') {
      return;
    }
    if ((MOBILE_LYRICS_PROVIDERS as readonly string[]).includes(id)) {
      const provider = id as MobileLyricsSource;
      if (!ordered.includes(provider)) {
        ordered.push(provider);
      }
    }
  };

  push(mainProvider);
  push(fallbackProvider);
  for (const provider of MOBILE_LYRICS_PROVIDERS) {
    push(provider);
  }

  return ordered;
};

export const fetchMobileLyrics = async (
  options: MobileLyricsFetchOptions,
): Promise<MobileLyricsResult | null> => {
  const {
    track,
    preferSynced = true,
    mainProvider = 'nuclear',
    fallbackProvider = 'lrclib',
    signal,
    force = false,
  } = options;

  const key = getMobileLyricsCacheKey(track);
  if (!force) {
    const cached = lyricsCache.get(key);
    if (cached) {
      return cached;
    }
  }

  const target = buildLyricsTarget(track);
  if (!target.artist && !target.title) {
    return null;
  }

  const providers = normalizeProviderOrder(mainProvider, fallbackProvider);
  let selected: { source: string; text: string; synced: boolean } | null = null;
  let firstPlain: { source: string; text: string } | null = null;

  for (const provider of providers) {
    if (signal?.aborted) {
      throw new DOMException('Aborted', 'AbortError');
    }

    try {
      const result = await fetchMobileLyricsProvider(
        provider,
        target,
        track,
        signal,
      );
      if (!result) {
        continue;
      }

      if (result.instrumental) {
        const instrumentalResult = toResult(result.source, '', false, true);
        lyricsCache.set(key, instrumentalResult);
        return instrumentalResult;
      }

      const syncedText = result.synced?.trim() ?? '';
      const plainText = result.plain?.trim() ?? '';
      const hasSynced = Boolean(syncedText && parseLrc(syncedText).length > 0);

      if (!selected) {
        const preferred = preferSynced
          ? syncedText || plainText
          : plainText || syncedText;
        if (preferred) {
          selected = {
            source: result.source,
            text: preferred,
            synced: hasSynced && preferred === syncedText,
          };
        }
      }

      if (!firstPlain && plainText) {
        firstPlain = { source: result.source, text: plainText };
      }

      if (preferSynced && hasSynced) {
        selected = { source: result.source, text: syncedText, synced: true };
        break;
      }

      if (!preferSynced && plainText) {
        selected = { source: result.source, text: plainText, synced: false };
        break;
      }
    } catch (error) {
      if (isAbortError(error) || signal?.aborted) {
        throw error instanceof Error
          ? error
          : new DOMException('Aborted', 'AbortError');
      }
      Logger.lyrics.debug(`Mobile lyrics provider failed: ${provider}`);
    }
  }

  const finalPick =
    selected ?? (firstPlain ? { ...firstPlain, synced: false } : null);
  if (!finalPick) {
    return null;
  }

  const resolved = toResult(finalPick.source, finalPick.text, finalPick.synced);
  lyricsCache.set(key, resolved);
  return resolved;
};
