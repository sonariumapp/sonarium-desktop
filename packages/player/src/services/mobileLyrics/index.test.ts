import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  INSTRUMENTAL_LYRICS,
  LINE_SYNCED_LYRICS,
} from '../../test/fixtures/lyrics';
import { createTrack } from '../../test/fixtures/queue';
import { httpHost } from '../httpHost';
import { lyricsHost } from '../lyricsHost';
import {
  clearMobileLyricsCache,
  fetchMobileLyrics,
  fetchNuclearLyrics,
} from './index';

const urlHost = (url: string): string => {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
};

vi.mock('../httpHost', () => ({
  httpHost: { fetch: vi.fn() },
}));

vi.mock('../lyricsHost', () => ({
  lyricsHost: { getLyricsForTrack: vi.fn() },
}));

const fetchMock = vi.mocked(httpHost.fetch);
const getLyricsMock = vi.mocked(lyricsHost.getLyricsForTrack);

const json = (body: unknown, status = 200) => ({
  status,
  headers: {},
  body: JSON.stringify(body),
});

const lrclibHit = (syncedLyrics: string) =>
  json([
    {
      trackName: 'Fallback Song',
      artistName: 'Test Artist',
      duration: 180,
      syncedLyrics,
      plainLyrics: 'First line\nSecond line',
    },
  ]);

const neteaseRoutes = (title: string) => ({
  search: json({
    result: {
      songs: [
        {
          id: 42,
          name: title,
          dt: 180000,
          ar: [{ name: 'Test Artist' }],
        },
      ],
    },
  }),
  lyric: json({ lrc: { lyric: '[00:02.00] Netease line' } }),
});

describe('mobileLyrics engine', () => {
  afterEach(() => {
    clearMobileLyricsCache();
    vi.clearAllMocks();
  });

  it('tries the nuclear plugin lyrics first and falls back to lrclib', async () => {
    getLyricsMock.mockResolvedValue([]);
    fetchMock.mockImplementation(async (url) => {
      if (urlHost(url) === 'lrclib.net') {
        return lrclibHit('[00:01.00] First line\n[00:05.00] Second line');
      }
      throw new Error(`unexpected url: ${url}`);
    });

    const result = await fetchMobileLyrics({
      track: createTrack('Fallback Song'),
    });

    expect(getLyricsMock).toHaveBeenCalled();
    expect(result?.source).toBe('LRCLIB');
    expect(result?.synced).toBe(true);
    expect(result?.lines[0]).toEqual({ timeSec: 1, text: 'First line' });
    expect(result?.plainText).toBe('First line\nSecond line');
  });

  it('falls through to netease when nuclear and lrclib have nothing', async () => {
    getLyricsMock.mockResolvedValue([]);
    fetchMock.mockImplementation(async (url) => {
      if (urlHost(url) === 'lrclib.net') {
        return json([]);
      }
      if (
        urlHost(url) === 'music.163.com' &&
        url.includes('/api/cloudsearch')
      ) {
        return neteaseRoutes('Fallback Song').search;
      }
      if (urlHost(url) === 'music.163.com' && url.includes('/api/song/lyric')) {
        return neteaseRoutes('Fallback Song').lyric;
      }
      throw new Error(`unexpected url: ${url}`);
    });

    const result = await fetchMobileLyrics({
      track: createTrack('Fallback Song'),
    });

    expect(result?.source).toBe('Netease');
    expect(result?.synced).toBe(true);
    expect(result?.lines[0]).toEqual({ timeSec: 2, text: 'Netease line' });
  });

  it('converts attributed line-synced lyrics to lrc and plain text', async () => {
    getLyricsMock.mockResolvedValue([
      {
        providerId: 'lrclib-plugin',
        providerName: 'LRCLIB',
        lyrics: LINE_SYNCED_LYRICS,
      },
    ]);

    const result = await fetchNuclearLyrics(createTrack('Test Song'));

    expect(result?.source).toBe('LRCLIB');
    expect(result?.synced).toBe('[00:01.00] Synced line');
    expect(result?.plain).toBe('Synced line');
  });

  it('flags instrumental attributed lyrics', async () => {
    getLyricsMock.mockResolvedValue([
      {
        providerId: 'lrclib-plugin',
        providerName: 'LRCLIB',
        lyrics: INSTRUMENTAL_LYRICS,
      },
    ]);

    const result = await fetchNuclearLyrics(createTrack('Test Song'));

    expect(result?.instrumental).toBe(true);
  });

  it('aborts before any provider when the signal is already aborted', async () => {
    const controller = new AbortController();
    controller.abort();

    await expect(
      fetchMobileLyrics({
        track: createTrack('Abort Song'),
        signal: controller.signal,
      }),
    ).rejects.toThrow('Aborted');
    expect(getLyricsMock).not.toHaveBeenCalled();
  });

  it('propagates an abort raised mid-lookup and keeps the cache clean', async () => {
    const controller = new AbortController();
    getLyricsMock.mockImplementation(async () => {
      controller.abort();
      return [];
    });

    await expect(
      fetchMobileLyrics({
        track: createTrack('Mid Abort Song'),
        signal: controller.signal,
      }),
    ).rejects.toThrow('Aborted');

    getLyricsMock.mockResolvedValue([]);
    fetchMock.mockImplementation(async () => json([]));
    const retry = await fetchMobileLyrics({
      track: createTrack('Mid Abort Song'),
    });
    expect(getLyricsMock).toHaveBeenCalledTimes(2);
    expect(retry).toBeNull();
  });

  it('backs off lrclib after a rate limit and reuses the cooldown', async () => {
    getLyricsMock.mockResolvedValue([]);
    let lrclibCalls = 0;
    fetchMock.mockImplementation(async (url) => {
      if (urlHost(url) === 'lrclib.net') {
        lrclibCalls++;
        return { status: 429, headers: {}, body: '' };
      }
      if (
        urlHost(url) === 'music.163.com' &&
        url.includes('/api/cloudsearch')
      ) {
        return neteaseRoutes('Cooldown Song').search;
      }
      if (urlHost(url) === 'music.163.com' && url.includes('/api/song/lyric')) {
        return neteaseRoutes('Cooldown Song').lyric;
      }
      throw new Error(`unexpected url: ${url}`);
    });

    const first = await fetchMobileLyrics({
      track: createTrack('Cooldown Song'),
      force: true,
    });
    expect(first?.source).toBe('Netease');

    const callsAfterFirst = lrclibCalls;
    const second = await fetchMobileLyrics({
      track: createTrack('Cooldown Song'),
      force: true,
    });
    expect(second?.source).toBe('Netease');
    expect(lrclibCalls).toBe(callsAfterFirst);
  });
});
