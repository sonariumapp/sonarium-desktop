import type { Track } from '@nuclearplayer/model';

import type { MobileLyricsTarget } from './types';

const safe = (value: unknown): string => String(value ?? '').trim();

export const cleanMetadataForLookup = (value: unknown): string =>
  safe(value)
    // YouTube titles: "Song | Official Lyric Video"
    .replace(/(?:^|\s)\|.*$/, '')
    .replace(
      /[[(]\s*(?:feat\.?|ft\.?|with|official|remaster(?:ed)?|deluxe|live|bonus|radio\s+edit|version|video|hq|hd|audio|lyrics?|lirik|mv|m\/v|music\s+video|visuali[sz]er|karaoke)\b[^\])]*[\])]/gi,
      '',
    )
    .replace(/(?:^|\s)(?:feat\.?|ft\.?)\s+.*$/i, '')
    .replace(
      /[-–]\s*(?:single|(?:\d{4}\s+)?remaster(?:ed)?|radio\s+edit|live)\b.*$/i,
      '',
    )
    .replace(/\s+/g, ' ')
    .trim();

export const cleanArtistForLookup = (value: unknown): string =>
  cleanMetadataForLookup(value)
    .replace(/-\s?Topic$/i, '')
    .replace(/VEVO$/i, '')
    .trim();

/** lyrics.ovh matches on the base title, so drop any parenthetical suffix. */
export const cleanTitleForOvh = (value: unknown): string =>
  safe(value)
    .replace(/\s*\([^)]*\)\s*/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

export const normalizeArtist = (track: Track): string => {
  const artists = track.artists
    ?.map((artist) => artist?.name)
    .filter(Boolean)
    .join(', ');

  return safe(artists || track.album?.artists?.[0]?.name);
};

export const normalizeTrackTitle = (track: Track): string => safe(track.title);

export const buildLyricsTarget = (track: Track): MobileLyricsTarget => {
  const channel = cleanArtistForLookup(normalizeArtist(track));
  const fullTitle =
    cleanMetadataForLookup(normalizeTrackTitle(track)) ||
    normalizeTrackTitle(track);

  let artist = channel;
  let title = fullTitle;

  const parts = fullTitle.match(/^(.+?)\s[-–—]\s(.+)$/);
  if (parts) {
    artist = parts[1].trim();
    title = parts[2].trim();
  }

  const durationMs = track.durationMs ?? 0;

  return {
    artist,
    title,
    fullTitle,
    artistHint: `${channel} ${artist}`,
    durationSec:
      Number.isFinite(durationMs) && durationMs > 0 ? durationMs / 1000 : 0,
  };
};

const normalizeForMatch = (value: unknown): string =>
  safe(value)
    .toLowerCase()
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[[(][^\])]{0,256}[\])]/g, ' ')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();

export const titleMatches = (
  found: unknown,
  target: Pick<MobileLyricsTarget, 'title' | 'fullTitle'>,
): boolean => {
  const a = normalizeForMatch(found);
  return [target.title, target.fullTitle].some((wanted) => {
    const b = normalizeForMatch(wanted);
    if (!a || !b) {
      return false;
    }
    if (a === b) {
      return true;
    }
    const [shorter, longer] = a.length < b.length ? [a, b] : [b, a];
    return shorter.length >= 4 && longer.includes(shorter);
  });
};

const ARTIST_FILLER_WORDS = new Set([
  'a',
  'an',
  'the',
  'and',
  'of',
  'in',
  'on',
  'to',
  'for',
  'at',
  'by',
  'with',
  'from',
  'feat',
  'ft',
  'official',
  'music',
  'tv',
  'band',
  'vevo',
]);

export const artistMatches = (
  found: unknown,
  target: Pick<MobileLyricsTarget, 'artistHint'>,
): boolean => {
  const hint = new Set(normalizeForMatch(target.artistHint).split(' '));
  return normalizeForMatch(found)
    .split(' ')
    .some(
      (word) =>
        word.length > 1 && !ARTIST_FILLER_WORDS.has(word) && hint.has(word),
    );
};

export type LyricsMatchCandidate<T> = {
  title: unknown;
  artist: unknown;
  durationSec: number;
  hasSynced: boolean;
  value: T;
};

export const pickBestMatch = <T>(
  items: LyricsMatchCandidate<T>[],
  target: Pick<
    MobileLyricsTarget,
    'title' | 'fullTitle' | 'artistHint' | 'durationSec'
  >,
): { item: LyricsMatchCandidate<T>; syncFits: boolean } | null => {
  let best: {
    item: LyricsMatchCandidate<T>;
    rank: number;
    syncFits: boolean;
  } | null = null;

  for (const item of items) {
    const gap =
      target.durationSec > 0 && item.durationSec > 0
        ? Math.abs(item.durationSec - target.durationSec)
        : null;

    if (!titleMatches(item.title, target)) {
      continue;
    }

    // Another artist's song with the same name, unless the length is spot on.
    if (!artistMatches(item.artist, target) && !(gap !== null && gap <= 2)) {
      continue;
    }

    const syncFits = item.hasSynced && (gap === null || gap <= 15);
    const rank = (syncFits ? 0 : 100) + (gap ?? 10);

    if (!best || rank < best.rank) {
      best = { item, rank, syncFits };
    }
  }

  return best ? { item: best.item, syncFits: best.syncFits } : null;
};
