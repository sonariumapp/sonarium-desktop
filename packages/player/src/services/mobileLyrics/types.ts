import type { Track } from '@nuclearplayer/model';

export type MobileLrcLine = {
  timeSec: number;
  text: string;
};

export type MobileLyricsSource =
  'nuclear' | 'lrclib' | 'netease' | 'kugou' | 'genius' | 'ovh';

export type MobileLyricsResult = {
  source: string;
  synced: boolean;
  instrumental: boolean;
  lines: MobileLrcLine[];
  plainText: string;
  raw: string;
};

export type MobileLyricsTarget = {
  artist: string;
  title: string;
  fullTitle: string;
  artistHint: string;
  durationSec: number;
};

export type MobileLyricsProviderResult = {
  source: string;
  synced: string;
  plain: string;
  instrumental?: boolean;
};

export type MobileLyricsFetchOptions = {
  track: Track;
  preferSynced?: boolean;
  mainProvider?: MobileLyricsSource | 'nuclear';
  fallbackProvider?: MobileLyricsSource | 'none';
  signal?: AbortSignal;
  /** Skip in-memory cache. */
  force?: boolean;
};

export type MobileLyricsProviderFetcher = (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
) => Promise<MobileLyricsProviderResult | null>;
