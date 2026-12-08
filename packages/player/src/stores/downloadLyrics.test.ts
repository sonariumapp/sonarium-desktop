import { writeTextFile } from '@tauri-apps/plugin-fs';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { Track } from '@nuclearplayer/model';

import { fetchMobileLyrics } from '../services/mobileLyrics';
import {
  fetchAndStoreDownloadedLyrics,
  getTrackDownloadKey,
} from './downloadStore';

vi.mock('@tauri-apps/plugin-fs', () => ({
  BaseDirectory: { AppData: 'AppData' },
  readFile: vi.fn(),
  remove: vi.fn(),
  stat: vi.fn(),
  writeTextFile: vi.fn(),
}));

vi.mock('../services/mobileLyrics', () => ({
  fetchMobileLyrics: vi.fn(),
}));

const writeMock = vi.mocked(writeTextFile);
const fetchLyricsMock = vi.mocked(fetchMobileLyrics);

const track: Track = {
  title: 'Offline Song',
  artists: [{ name: 'Test Artist', roles: [] }],
  source: { provider: 'spotify', id: 'offline-song' },
};

describe('fetchAndStoreDownloadedLyrics', () => {
  afterEach(() => {
    vi.clearAllMocks();
  });

  it('writes the fetched lyrics next to the download', async () => {
    fetchLyricsMock.mockResolvedValue({
      source: 'LRCLIB',
      synced: true,
      instrumental: false,
      lines: [{ timeSec: 5, text: 'Stored line' }],
      plainText: 'Stored line',
      raw: '[00:05.00] Stored line',
    });

    const key = getTrackDownloadKey(track);
    await expect(fetchAndStoreDownloadedLyrics(key, track)).resolves.toBe(
      `${key}.lyrics.json`,
    );

    expect(writeMock).toHaveBeenCalledWith(
      `downloads/${key}.lyrics.json`,
      expect.stringContaining('"text":"Stored line"'),
      { baseDir: 'AppData' },
    );
  });

  it('skips the write when no provider returns lyrics', async () => {
    fetchLyricsMock.mockResolvedValue(null);

    await expect(
      fetchAndStoreDownloadedLyrics(getTrackDownloadKey(track), track),
    ).resolves.toBeUndefined();
    expect(writeMock).not.toHaveBeenCalled();
  });

  it('never fails the download when the lyrics write fails', async () => {
    fetchLyricsMock.mockResolvedValue({
      source: 'LRCLIB',
      synced: false,
      instrumental: false,
      lines: [],
      plainText: 'Plain line',
      raw: 'Plain line',
    });
    writeMock.mockRejectedValueOnce(new Error('disk full'));

    await expect(
      fetchAndStoreDownloadedLyrics(getTrackDownloadKey(track), track),
    ).resolves.toBeUndefined();
  });
});
