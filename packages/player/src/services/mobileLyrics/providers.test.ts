import { afterEach, describe, expect, it, vi } from 'vitest';

import { httpHost } from '../httpHost';
import { Logger } from '../logger';
import {
  cleanOvhLyrics,
  fetchNeteaseLyrics,
  fetchOvhLyrics,
  LYRICS_USER_AGENT,
  MOBILE_LYRICS_PROVIDERS,
} from './providers';
import type { MobileLyricsTarget } from './types';

vi.mock('../httpHost', () => ({
  httpHost: { fetch: vi.fn() },
}));

const fetchMock = vi.mocked(httpHost.fetch);

const json = (body: unknown, status = 200) => ({
  status,
  headers: {},
  body: JSON.stringify(body),
});

const makeTarget = (
  overrides: Partial<MobileLyricsTarget> = {},
): MobileLyricsTarget => ({
  artist: 'Test Artist',
  title: 'Test Song',
  fullTitle: 'Test Song',
  artistHint: 'Test Artist',
  durationSec: 180,
  ...overrides,
});

const NETEASE_HEADERS = {
  'User-Agent': LYRICS_USER_AGENT,
  Referer: 'https://music.163.com/',
};

describe('netease provider', () => {
  afterEach(() => {
    vi.clearAllMocks();
  });

  it('searches /api/search/get, sends headers and maps artists/duration', async () => {
    fetchMock.mockImplementation(async (url) => {
      if (url.includes('/api/search/get')) {
        return json({
          result: {
            songs: [
              {
                id: 42,
                name: 'Test Song',
                duration: 180000,
                artists: [{ name: 'Test Artist' }],
              },
            ],
          },
        });
      }
      if (url.includes('/api/song/lyric')) {
        return json({ lrc: { lyric: '[00:02.00] Netease line' } });
      }
      throw new Error(`unexpected url: ${url}`);
    });

    const result = await fetchNeteaseLyrics(makeTarget());

    expect(result).toEqual({
      source: 'Netease',
      synced: '[00:02.00] Netease line',
      plain: 'Netease line',
    });

    const searchCall = fetchMock.mock.calls[0];
    const searchUrl = new URL(String(searchCall[0]));
    expect(searchUrl.pathname).toBe('/api/search/get');
    expect(searchUrl.searchParams.get('s')).toBe('Test Artist Test Song');
    expect(searchUrl.searchParams.get('type')).toBe('1');
    expect(searchUrl.searchParams.get('limit')).toBe('8');
    expect(searchCall[1]).toEqual({ headers: NETEASE_HEADERS });

    const lyricCall = fetchMock.mock.calls[1];
    const lyricUrl = new URL(String(lyricCall[0]));
    expect(lyricUrl.pathname).toBe('/api/song/lyric');
    expect(lyricUrl.searchParams.get('id')).toBe('42');
    expect(lyricUrl.searchParams.get('lv')).toBe('1');
    expect(lyricUrl.searchParams.get('kv')).toBe('1');
    expect(lyricUrl.searchParams.get('tv')).toBe('-1');
    expect(lyricCall[1]).toEqual({ headers: NETEASE_HEADERS });
  });

  it('treats pureMusic as instrumental', async () => {
    fetchMock
      .mockResolvedValueOnce(
        json({
          result: {
            songs: [
              {
                id: 7,
                name: 'Test Song',
                duration: 180000,
                artists: [{ name: 'Test Artist' }],
              },
            ],
          },
        }),
      )
      .mockResolvedValueOnce(json({ pureMusic: true }));

    const result = await fetchNeteaseLyrics(makeTarget());

    expect(result).toEqual({
      source: 'Netease',
      synced: '',
      plain: '',
      instrumental: true,
    });
  });

  it('returns no result when nolyric is set', async () => {
    fetchMock
      .mockResolvedValueOnce(
        json({
          result: {
            songs: [
              {
                id: 8,
                name: 'Test Song',
                duration: 180000,
                artists: [{ name: 'Test Artist' }],
              },
            ],
          },
        }),
      )
      .mockResolvedValueOnce(json({ nolyric: true }));

    await expect(fetchNeteaseLyrics(makeTarget())).resolves.toBeNull();
  });

  it('does not treat a distant recording as synced', async () => {
    fetchMock.mockImplementation(async (url) => {
      if (url.includes('/api/search/get')) {
        return json({
          result: {
            songs: [
              {
                id: 9,
                name: 'Test Song',
                duration: 300000,
                artists: [{ name: 'Test Artist' }],
              },
            ],
          },
        });
      }
      return json({ lrc: { lyric: '[00:02.00] Netease line' } });
    });

    const result = await fetchNeteaseLyrics(makeTarget());

    expect(result?.synced).toBe('');
    expect(result?.plain).toBe('Netease line');
  });

  it('rejects a different artist with a distant duration before fetching lyrics', async () => {
    fetchMock.mockResolvedValueOnce(
      json({
        result: {
          songs: [
            {
              id: 10,
              name: 'Test Song',
              duration: 300000,
              artists: [{ name: 'Someone Else' }],
            },
          ],
        },
      }),
    );

    await expect(fetchNeteaseLyrics(makeTarget())).resolves.toBeNull();
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it('does not log the request url when a request fails', async () => {
    fetchMock.mockRejectedValueOnce(
      new Error('failed https://music.163.com/api/search/get?s=secret+query'),
    );
    const debugSpy = vi
      .spyOn(Logger.lyrics, 'debug')
      .mockResolvedValue(undefined);

    await expect(fetchNeteaseLyrics(makeTarget())).resolves.toBeNull();

    expect(debugSpy).toHaveBeenCalledWith('NetEase request failed');
    const logged = debugSpy.mock.calls.map(([message]) => String(message));
    expect(logged.join('\n')).not.toContain('secret');
    expect(logged.join('\n')).not.toContain('http');
    debugSpy.mockRestore();
  });
});

describe('ovh provider', () => {
  afterEach(() => {
    vi.clearAllMocks();
  });

  it('encodes the lookup, strips title parentheses, sends ua and cleans prefix', async () => {
    fetchMock.mockResolvedValueOnce(
      json({
        lyrics:
          'Paroles de la chanson Test Song par Test Artist\r\n\r\nFirst line\r\nSecond line',
      }),
    );

    const result = await fetchOvhLyrics(
      makeTarget({
        artist: 'AC/DC & Friends',
        title: 'Test Song (Live at Wembley)',
      }),
    );

    expect(result).toEqual({
      source: 'Lyrics.ovh',
      synced: '',
      plain: 'First line\nSecond line',
    });
    const call = fetchMock.mock.calls[0];
    expect(String(call[0])).toBe(
      'https://api.lyrics.ovh/v1/AC%2FDC%20%26%20Friends/Test%20Song',
    );
    expect(call[1]).toEqual({ headers: { 'User-Agent': LYRICS_USER_AGENT } });
  });

  it('returns null without a request when the title is only parenthesis', async () => {
    await expect(
      fetchOvhLyrics(makeTarget({ title: '(Live)' })),
    ).resolves.toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('cleans ovh prefixes and line endings', () => {
    expect(
      cleanOvhLyrics(
        '\uFEFF Paroles de la chanson Song par Artist\n\nLine one\r\nLine two',
      ),
    ).toBe('Line one\nLine two');
    expect(cleanOvhLyrics('Line')).toBe('Line');
  });
});

describe('built-in provider list', () => {
  it('does not include a genius third-party lookup', () => {
    expect(MOBILE_LYRICS_PROVIDERS).not.toContain('genius');
  });
});
