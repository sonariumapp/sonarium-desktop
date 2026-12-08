import isNil from 'lodash-es/isNil';

import type { Lyrics, Track } from '@nuclearplayer/model';
import type { AttributedLyrics } from '@nuclearplayer/plugin-sdk';

import { httpHost } from '../httpHost';
import { Logger } from '../logger';
import { lyricsHost } from '../lyricsHost';
import { parseLrc, stripLrcTimestamps } from './lrc';
import { pickBestMatch } from './metadata';
import type { MobileLyricsProviderResult, MobileLyricsTarget } from './types';

const safe = (value: unknown): string => String(value ?? '').trim();

const fetchJson = async <T>(
  url: string,
  signal?: AbortSignal,
): Promise<T | null> => {
  if (signal?.aborted) {
    throw new DOMException('Aborted', 'AbortError');
  }

  try {
    const response = await httpHost.fetch(url);
    if (signal?.aborted) {
      throw new DOMException('Aborted', 'AbortError');
    }
    if (response.status < 200 || response.status >= 300 || !response.body) {
      return null;
    }
    return JSON.parse(response.body) as T;
  } catch (error) {
    if (signal?.aborted) {
      throw error instanceof Error
        ? error
        : new DOMException('Aborted', 'AbortError');
    }
    Logger.lyrics?.debug?.(`Lyrics provider request failed: ${url}`);
    return null;
  }
};

const decodeBase64Utf8 = (value: string): string => {
  const bytes = Uint8Array.from(atob(value), (char) => char.charCodeAt(0));
  return new TextDecoder().decode(bytes);
};

const hasSyncedLines = (lrc: string): boolean =>
  parseLrc(lrc).some((line) => line.timeSec >= 0);

const attributedLyricsToPlain = (lyrics: Lyrics): string => {
  if (lyrics.type === 'instrumental') {
    return '';
  }

  return lyrics.sections
    .flatMap((section) => section.lines)
    .map((line) =>
      line.segments
        .map((segment) => segment?.text ?? '')
        .join('')
        .trim(),
    )
    .filter(Boolean)
    .join('\n')
    .trim();
};

const attributedLyricsToLrc = (lyrics: Lyrics): string => {
  if (lyrics.type !== 'lineSynced' && lyrics.type !== 'wordSynced') {
    return '';
  }

  const lines = lyrics.sections
    .flatMap((section) => section.lines)
    .map((line) => {
      const timeSec = Number(line.startMs) / 1000;
      const text = line.segments
        .map((segment) => segment?.text ?? '')
        .join('')
        .trim();
      return { timeSec, text };
    })
    .filter(
      (line) => Number.isFinite(line.timeSec) && line.timeSec >= 0 && line.text,
    )
    .sort((a, b) => a.timeSec - b.timeSec);

  return lines
    .map((line) => {
      const minutes = Math.floor(line.timeSec / 60);
      const seconds = Math.floor(line.timeSec % 60);
      const centiseconds = Math.floor((line.timeSec % 1) * 100);
      return `[${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${String(centiseconds).padStart(2, '0')}] ${line.text}`;
    })
    .join('\n');
};

const pickAttributedResult = (
  attributed: AttributedLyrics[],
): MobileLyricsProviderResult | null => {
  let firstPlain: MobileLyricsProviderResult | null = null;

  for (const entry of attributed) {
    const lyr = entry?.lyrics;
    if (isNil(lyr)) {
      continue;
    }

    if (lyr.type === 'instrumental') {
      return {
        source: entry.providerName || 'Nuclear',
        synced: '',
        plain: '',
        instrumental: true,
      };
    }

    if (lyr.type === 'lineSynced' || lyr.type === 'wordSynced') {
      const lrc = attributedLyricsToLrc(lyr);
      if (lrc && hasSyncedLines(lrc)) {
        return {
          source: entry.providerName || 'Nuclear',
          synced: lrc,
          plain: stripLrcTimestamps(lrc),
        };
      }
    }

    if (
      !firstPlain &&
      (lyr.type === 'plain' ||
        lyr.type === 'lineSynced' ||
        lyr.type === 'wordSynced')
    ) {
      const plain = attributedLyricsToPlain(lyr);
      if (plain) {
        firstPlain = {
          source: entry.providerName || 'Nuclear',
          synced: '',
          plain,
        };
      }
    }
  }

  return firstPlain;
};

export const fetchNuclearLyrics = async (
  track: Track,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  try {
    const attributed = await lyricsHost.getLyricsForTrack(track);
    if (signal?.aborted) {
      throw new DOMException('Aborted', 'AbortError');
    }
    if (!Array.isArray(attributed) || attributed.length === 0) {
      return null;
    }
    return pickAttributedResult(attributed);
  } catch (error) {
    if (signal?.aborted) {
      throw error instanceof Error
        ? error
        : new DOMException('Aborted', 'AbortError');
    }
    Logger.lyrics?.warn?.('Nuclear lyrics lookup failed');
    return null;
  }
};

type LrclibResult = {
  trackName?: string;
  artistName?: string;
  duration?: number;
  syncedLyrics?: string | null;
  plainLyrics?: string | null;
  instrumental?: boolean;
};

let lrclibCooldownUntil = 0;
let lrclibFailures = 0;

export const fetchLrclibLyrics = async (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  if (Date.now() < lrclibCooldownUntil) {
    return null;
  }

  const searches: Record<string, string>[] = [
    { track_name: target.title, artist_name: target.artist },
    { q: `${target.artist} ${target.title}`.trim() },
  ];

  const items: Array<{
    title: string;
    artist: string;
    durationSec: number;
    hasSynced: boolean;
    value: LrclibResult;
  }> = [];

  let best: ReturnType<typeof pickBestMatch<LrclibResult>> = null;

  for (const query of searches) {
    const url = `https://lrclib.net/api/search?${new URLSearchParams(query).toString()}`;
    try {
      const response = await httpHost.fetch(url, {
        headers: { 'User-Agent': 'SonariumDesktop/1.0.0-beta.1' },
      });
      if (signal?.aborted) {
        throw new DOMException('Aborted', 'AbortError');
      }

      if (response.status === 429 || response.status >= 500) {
        lrclibFailures++;
        lrclibCooldownUntil =
          Date.now() +
          Math.min(10 * 60 * 1000, 15000 * Math.pow(2, lrclibFailures - 1));
        return null;
      }

      if (response.status >= 200 && response.status < 300 && response.body) {
        lrclibFailures = 0;
        const results = JSON.parse(response.body) as unknown;
        if (Array.isArray(results)) {
          for (const result of results as LrclibResult[]) {
            items.push({
              title: safe(result.trackName),
              artist: safe(result.artistName),
              durationSec: Number(result.duration) || 0,
              hasSynced: Boolean(result.syncedLyrics),
              value: result,
            });
          }
        }
      }
    } catch (error) {
      if (signal?.aborted) {
        throw error instanceof Error
          ? error
          : new DOMException('Aborted', 'AbortError');
      }
      Logger.lyrics?.debug?.(`LRCLIB request failed: ${url}`);
    }

    best = pickBestMatch(items, target);
    if (best?.syncFits) {
      break;
    }
  }

  if (!best) {
    return null;
  }

  if (best.item.value.instrumental) {
    return { source: 'LRCLIB', synced: '', plain: '', instrumental: true };
  }

  const synced = safe(best.item.value.syncedLyrics);
  const plain = safe(best.item.value.plainLyrics) || stripLrcTimestamps(synced);

  if (!synced && !plain) {
    return null;
  }

  return {
    source: 'LRCLIB',
    synced: best.syncFits ? synced : '',
    plain,
  };
};

type NeteaseSearch = {
  result?: {
    songs?: Array<{
      id?: number;
      name?: string;
      dt?: number;
      ar?: Array<{ name?: string }>;
    }>;
  };
};

export const fetchNeteaseLyrics = async (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  const params = new URLSearchParams({
    s: `${target.artist} ${target.title}`.trim(),
    type: '1',
    limit: '10',
  });

  const search = await fetchJson<NeteaseSearch>(
    `https://music.163.com/api/cloudsearch/pc?${params.toString()}`,
    signal,
  );
  const songs = Array.isArray(search?.result?.songs) ? search.result.songs : [];

  const best = pickBestMatch(
    songs.map((song) => ({
      title: safe(song.name),
      artist: (song.ar || []).map((entry) => safe(entry?.name)).join(' '),
      durationSec: (Number(song.dt) || 0) / 1000,
      hasSynced: true,
      value: song,
    })),
    target,
  );

  if (!best?.item.value.id) {
    return null;
  }

  const data = await fetchJson<{ lrc?: { lyric?: string } }>(
    `https://music.163.com/api/song/lyric?id=${best.item.value.id}&lv=-1&kv=-1&tv=-1`,
    signal,
  );

  const lyric = safe(data?.lrc?.lyric);
  if (!lyric) {
    return null;
  }

  return {
    source: 'Netease',
    synced: best.syncFits ? lyric : '',
    plain: stripLrcTimestamps(lyric),
  };
};

type KugouSearch = {
  candidates?: Array<{
    id?: string | number;
    accesskey?: string;
    song?: string;
    singer?: string;
    duration?: number;
  }>;
};

export const fetchKugouLyrics = async (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  const params = new URLSearchParams({
    ver: '1',
    man: 'yes',
    client: 'mobi',
    keyword: `${target.artist} - ${target.title}`.trim(),
    duration: String(Math.round(target.durationSec * 1000)),
    hash: '',
  });

  const search = await fetchJson<KugouSearch>(
    `https://krcs.kugou.com/search?${params.toString()}`,
    signal,
  );
  const candidates = Array.isArray(search?.candidates) ? search.candidates : [];

  const best = pickBestMatch(
    candidates.map((candidate) => ({
      title: safe(candidate.song),
      artist: safe(candidate.singer),
      durationSec: (Number(candidate.duration) || 0) / 1000,
      hasSynced: true,
      value: candidate,
    })),
    target,
  );

  if (!best?.item.value.id || !best.item.value.accesskey) {
    return null;
  }

  const download = new URLSearchParams({
    ver: '1',
    client: 'pc',
    id: String(best.item.value.id),
    accesskey: String(best.item.value.accesskey),
    fmt: 'lrc',
    charset: 'utf8',
  });

  const data = await fetchJson<{ content?: string }>(
    `https://lyrics.kugou.com/download?${download.toString()}`,
    signal,
  );

  const lyric = data?.content ? decodeBase64Utf8(data.content) : '';
  if (!lyric) {
    return null;
  }

  return {
    source: 'Kugou',
    synced: best.syncFits ? lyric : '',
    plain: stripLrcTimestamps(lyric),
  };
};

export const fetchGeniusLyrics = async (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  const data = await fetchJson<{ lyrics?: string }>(
    `https://lyrist.vercel.app/api/${encodeURIComponent(target.artist)}/${encodeURIComponent(target.title)}`,
    signal,
  );

  const lyric = safe(data?.lyrics);
  if (!lyric) {
    return null;
  }

  return { source: 'Genius', synced: '', plain: lyric };
};

export const fetchOvhLyrics = async (
  target: MobileLyricsTarget,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  const data = await fetchJson<{ lyrics?: string }>(
    `https://api.lyrics.ovh/v1/${encodeURIComponent(target.artist)}/${encodeURIComponent(target.title)}`,
    signal,
  );

  const lyric = safe(data?.lyrics);
  if (!lyric) {
    return null;
  }

  return { source: 'Lyrics.ovh', synced: '', plain: lyric };
};

export const MOBILE_LYRICS_PROVIDERS = [
  'nuclear',
  'lrclib',
  'netease',
  'kugou',
  'genius',
  'ovh',
] as const;

export const fetchMobileLyricsProvider = async (
  provider: (typeof MOBILE_LYRICS_PROVIDERS)[number],
  target: MobileLyricsTarget,
  track: Track,
  signal?: AbortSignal,
): Promise<MobileLyricsProviderResult | null> => {
  switch (provider) {
    case 'nuclear':
      return fetchNuclearLyrics(track, signal);
    case 'lrclib':
      return fetchLrclibLyrics(target, signal);
    case 'netease':
      return fetchNeteaseLyrics(target, signal);
    case 'kugou':
      return fetchKugouLyrics(target, signal);
    case 'genius':
      return fetchGeniusLyrics(target, signal);
    case 'ovh':
      return fetchOvhLyrics(target, signal);
    default:
      return null;
  }
};
