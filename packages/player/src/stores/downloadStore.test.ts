import * as fs from '@tauri-apps/plugin-fs';
import { LazyStore } from '@tauri-apps/plugin-store';
import { beforeEach, describe, expect, it, vi, type Mock } from 'vitest';

import type { Track } from '@nuclearplayer/model';

import { resetInMemoryTauriStore } from '../test/utils/inMemoryTauriStore';
import { getTrackDownloadKey, useDownloadStore } from './downloadStore';

const {
  downloadFileMock,
  cancelDownloadMock,
  getFreeSpaceMock,
  fetchLyricsMock,
  toastMock,
} = vi.hoisted(() => ({
  downloadFileMock: vi.fn(),
  cancelDownloadMock: vi.fn(),
  getFreeSpaceMock: vi.fn(),
  fetchLyricsMock: vi.fn(),
  toastMock: {
    info: vi.fn(),
    error: vi.fn(),
    loading: vi.fn(),
    success: vi.fn(),
  },
}));

vi.mock('@tauri-apps/plugin-fs', () => ({
  BaseDirectory: { AppData: '/home/user/.local/share/com.nuclearplayer' },
  readDir: vi.fn(),
  readFile: vi.fn(),
  remove: vi.fn(),
  stat: vi.fn(),
  writeTextFile: vi.fn(),
}));

vi.mock('../services/tauri/commands', () => ({
  downloadFile: downloadFileMock,
  cancelDownload: cancelDownloadMock,
  getFreeSpace: getFreeSpaceMock,
}));

vi.mock('../services/mobileLyrics', () => ({
  fetchMobileLyrics: fetchLyricsMock,
}));

vi.mock('sonner', () => ({ toast: toastMock }));

const makeTrack = (artist: string, title: string): Track => ({
  title,
  artists: [{ name: artist, roles: [] }],
  source: { provider: 'spotify', id: `${artist}-${title}` },
});

describe('downloadStore', () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    useDownloadStore.setState({
      items: {},
      downloadingKeys: {},
      isBatchDownloading: false,
      batchProgress: null,
    });
  });

  it('produces unique keys for distinct Cyrillic tracks', () => {
    const plastinki = makeTrack('Дурной Вкус', 'Пластинки');
    const shalandy = makeTrack('Марк Бернес', 'Шаланды полные кефали');
    const sudno = makeTrack('Molchat Doma', 'Судно (Борис Рыжий)');

    const keyPlastinki = getTrackDownloadKey(plastinki);
    const keyShalandy = getTrackDownloadKey(shalandy);
    const keySudno = getTrackDownloadKey(sudno);

    expect(keyPlastinki).not.toBe('_____450b8971');
    expect(keyShalandy).not.toBe('_____450b8971');
    expect(keyPlastinki).not.toBe(keyShalandy);
    expect(keyPlastinki).not.toBe(keySudno);
    expect(keyShalandy).not.toBe(keySudno);
    expect(keyPlastinki).toMatch(/^track_[0-9a-f]{8}$/);
  });

  it('migrates legacy colliding Cyrillic keys on loadFromDisk while preserving fileName', async () => {
    const store = new LazyStore('downloads.json');
    await store.set('items', {
      _____450b8971: {
        key: '_____450b8971',
        fileName: '_____450b8971.m4a',
        title: 'Пластинки',
        artist: 'Дурной Вкус',
        downloadedAtIso: '2026-11-25T10:00:00.000Z',
      },
    });

    await useDownloadStore.getState().loadFromDisk();

    const plastinki = makeTrack('Дурной Вкус', 'Пластинки');
    const otherRussian = makeTrack('Марк Бернес', 'Шаланды полные кефали');
    const expectedKey = getTrackDownloadKey(plastinki);

    const items = useDownloadStore.getState().items;
    expect(items['_____450b8971']).toBeUndefined();
    expect(items[expectedKey]).toBeDefined();
    expect(items[expectedKey].fileName).toBe('_____450b8971.m4a');
    expect(items[expectedKey].key).toBe(expectedKey);
    expect(useDownloadStore.getState().isDownloaded(plastinki)).toBe(true);
    expect(useDownloadStore.getState().isDownloaded(otherRussian)).toBe(false);
  });
});

const makeDownloadableTrack = (artist: string, title: string): Track => {
  const track = makeTrack(artist, title);
  return {
    ...track,
    streamCandidates: [
      {
        id: `${artist}-${title}-candidate`,
        title,
        durationMs: 1000,
        failed: false,
        lastResolvedAtIso: new Date().toISOString(),
        source: { provider: 'spotify', id: `${artist}-${title}` },
        stream: {
          url: 'https://example.com/audio.m4a',
          protocol: 'https',
          container: 'm4a',
          source: { provider: 'spotify', id: `${artist}-${title}` },
        },
      },
    ],
  };
};

const downloadedInfo = (
  track: Track,
  overrides: Record<string, unknown> = {},
) => {
  const key = getTrackDownloadKey(track);
  return {
    key,
    fileName: `${key}.m4a`,
    title: track.title,
    artist: track.artists?.[0]?.name ?? 'Unknown Artist',
    fileSize: 1024,
    downloadedAtIso: '2026-12-06T00:00:00.000Z',
    ...overrides,
  };
};

const resetDownloadState = () => {
  useDownloadStore.setState({
    items: {},
    downloadingKeys: {},
    downloadStates: {},
    cancelledKeys: {},
    batchCancelRequested: false,
    isBatchDownloading: false,
    batchProgress: null,
  });
};

describe('download low-space preflight', () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    vi.clearAllMocks();
    getFreeSpaceMock.mockResolvedValue(null);
    downloadFileMock.mockResolvedValue(undefined);
    cancelDownloadMock.mockResolvedValue(true);
    fetchLyricsMock.mockResolvedValue(null);
    resetDownloadState();
  });

  it('fails before downloading when free space is insufficient', async () => {
    const track = makeDownloadableTrack('Low Space', 'Single');
    const key = getTrackDownloadKey(track);
    getFreeSpaceMock.mockResolvedValue(1024 * 1024);

    await expect(
      useDownloadStore.getState().downloadTrack(track),
    ).resolves.toBe(false);

    expect(downloadFileMock).not.toHaveBeenCalled();
    const failed = useDownloadStore.getState().downloadStates[key];
    expect(failed?.phase).toBe('failed');
    expect(failed?.error).toMatch(/Not enough space/);
    expect(failed?.error).toMatch(/Free up space or remove some downloads/);
    expect(useDownloadStore.getState().items[key]).toBeUndefined();
  });

  it('does not start a batch download when total free space is too low', async () => {
    const first = makeDownloadableTrack('Low Space', 'One');
    const second = makeDownloadableTrack('Low Space', 'Two');
    const firstKey = getTrackDownloadKey(first);
    const secondKey = getTrackDownloadKey(second);
    getFreeSpaceMock.mockResolvedValue(1024 * 1024);

    await useDownloadStore.getState().downloadTracks([first, second]);

    expect(downloadFileMock).not.toHaveBeenCalled();
    const state = useDownloadStore.getState();
    expect(state.isBatchDownloading).toBe(false);
    expect(state.downloadStates[firstKey]).toBeUndefined();
    expect(state.downloadStates[secondKey]).toBeUndefined();
  });

  it('still calls the download command when enough space is reported', async () => {
    const track = makeDownloadableTrack('Room', 'Track');
    getFreeSpaceMock.mockResolvedValue(1024 * 1024 * 1024);
    const statMock = vi.mocked(fs.stat);
    statMock.mockResolvedValue({ size: 2048 } as Awaited<
      ReturnType<typeof fs.stat>
    >);
    vi.mocked(fs.writeTextFile).mockResolvedValue(undefined);
    vi.mocked(fs.readFile).mockResolvedValue(new Uint8Array());
    vi.mocked(fs.readDir).mockResolvedValue([]);

    await expect(
      useDownloadStore.getState().downloadTrack(track),
    ).resolves.toBe(true);

    expect(downloadFileMock).toHaveBeenCalledTimes(1);
    expect(
      useDownloadStore.getState().items[getTrackDownloadKey(track)],
    ).toBeDefined();
  });
});

describe('download deletion safety', () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    vi.clearAllMocks();
    getFreeSpaceMock.mockResolvedValue(null);
    vi.mocked(fs.remove).mockResolvedValue(undefined);
    resetDownloadState();
  });

  it('never deletes imported local files or paths outside downloads', async () => {
    const track = makeTrack('Local', 'File');
    const key = getTrackDownloadKey(track);
    useDownloadStore.setState({
      items: {
        [key]: downloadedInfo(track, {
          fileName: 'local-user-song.flac',
        }),
      },
    });

    await useDownloadStore.getState().removeDownload(track);

    expect(fs.remove).not.toHaveBeenCalled();
    expect(useDownloadStore.getState().items[key]).toBeUndefined();
  });

  it('skips path traversal names from corrupted download metadata', async () => {
    const track = makeTrack('Corrupt', 'Path');
    const key = getTrackDownloadKey(track);
    useDownloadStore.setState({
      items: {
        [key]: downloadedInfo(track, {
          fileName: '../local-user-song.flac',
        }),
      },
    });

    await useDownloadStore.getState().removeDownload(track);

    expect(fs.remove).not.toHaveBeenCalled();
  });

  it('clearAllDownloads removes only indexed download files', async () => {
    const safeTrack = makeTrack('Safe', 'Download');
    const localTrack = makeTrack('Local', 'User File');
    const safeKey = getTrackDownloadKey(safeTrack);
    const localKey = getTrackDownloadKey(localTrack);
    useDownloadStore.setState({
      items: {
        [safeKey]: downloadedInfo(safeTrack),
        [localKey]: downloadedInfo(localTrack, {
          fileName: 'local-user-song.flac',
        }),
      },
    });

    await useDownloadStore.getState().clearAllDownloads();

    const removeMock = fs.remove as Mock;
    expect(removeMock).toHaveBeenCalledTimes(1);
    expect(removeMock).toHaveBeenCalledWith(
      `downloads/${safeKey}.m4a`,
      expect.objectContaining({ baseDir: expect.anything() }),
    );
    expect(useDownloadStore.getState().items).toEqual({});
  });
});
