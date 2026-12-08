import { readTextFile } from '@tauri-apps/plugin-fs';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { getTrackDownloadKey, useDownloadStore } from '../stores/downloadStore';
import { useQueueStore } from '../stores/queue/queueStore';
import { createQueueItem } from '../test/fixtures/queue';
import {
  fetchLyricsForTrack,
  useMobileEnhancementsStore,
} from './mobileEnhancements';
import { fetchMobileLyrics, type MobileLyricsResult } from './mobileLyrics';

vi.mock('@tauri-apps/plugin-fs', () => ({
  BaseDirectory: { AppData: 'AppData' },
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
  readFile: vi.fn(),
  remove: vi.fn(),
  stat: vi.fn(),
}));

vi.mock('./mobileLyrics', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./mobileLyrics')>()),
  fetchMobileLyrics: vi.fn(),
}));

const fetchLyricsMock = vi.mocked(fetchMobileLyrics);
const readTextFileMock = vi.mocked(readTextFile);

const syncedResult = (text: string, timeSec: number): MobileLyricsResult => ({
  source: 'LRCLIB',
  synced: true,
  instrumental: false,
  lines: [{ timeSec, text }],
  plainText: text,
  raw: '',
});

describe('fetchLyricsForTrack', () => {
  afterEach(() => {
    useQueueStore.setState({ items: [], currentIndex: 0 });
    useMobileEnhancementsStore.setState({
      lyricsTrackItemId: null,
      syncedLyrics: [],
      plainLyrics: null,
      lyricsLoading: false,
    });
    vi.clearAllMocks();
  });

  it('ignores a stale lookup once a newer track takes over', async () => {
    const itemA = createQueueItem('Song A');
    const itemB = createQueueItem('Song B');
    useQueueStore.setState({ items: [itemA, itemB], currentIndex: 0 });

    let releaseA: (value: MobileLyricsResult | null) => void = () => {};
    const lookupA = new Promise<MobileLyricsResult | null>((resolve) => {
      releaseA = resolve;
    });
    fetchLyricsMock.mockImplementationOnce(() => lookupA);
    fetchLyricsMock.mockImplementationOnce(async () =>
      syncedResult('Line B', 3),
    );

    const pendingA = fetchLyricsForTrack(itemA.id, itemA.track);

    // The queue moves on to B while A's lookup is still in flight.
    useQueueStore.setState({ currentIndex: 1 });
    await fetchLyricsForTrack(itemB.id, itemB.track);

    releaseA(syncedResult('Line A', 1));
    await pendingA;

    const state = useMobileEnhancementsStore.getState();
    expect(state.lyricsTrackItemId).toBe(itemB.id);
    expect(state.syncedLyrics).toEqual([{ timeSec: 3, text: 'Line B' }]);
    expect(state.lyricsLoading).toBe(false);
  });

  it('uses lyrics saved with an offline download before asking providers', async () => {
    const item = createQueueItem('Downloaded Song');
    useQueueStore.setState({ items: [item], currentIndex: 0 });
    const key = getTrackDownloadKey(item.track);
    useDownloadStore.setState({
      items: {
        [key]: {
          key,
          fileName: `${key}.m4a`,
          title: item.track.title,
          artist: item.track.artists?.[0]?.name ?? 'Unknown',
          lyricsFileName: `${key}.lyrics.json`,
          downloadedAtIso: new Date().toISOString(),
        },
      },
    });
    readTextFileMock.mockResolvedValueOnce(
      JSON.stringify({
        version: 1,
        source: 'LRCLIB',
        synced: true,
        instrumental: false,
        lines: [{ timeSec: 5, text: 'Stored line' }],
        plainText: 'Stored line',
        raw: '[00:05.00] Stored line',
      }),
    );

    await fetchLyricsForTrack(item.id, item.track);

    expect(fetchLyricsMock).not.toHaveBeenCalled();
    expect(useMobileEnhancementsStore.getState().syncedLyrics).toEqual([
      { timeSec: 5, text: 'Stored line' },
    ]);
  });

  it('clears the loading state when every provider fails', async () => {
    const item = createQueueItem('Song A');
    useQueueStore.setState({ items: [item], currentIndex: 0 });

    fetchLyricsMock.mockRejectedValueOnce(
      new DOMException('Aborted', 'AbortError'),
    );

    await fetchLyricsForTrack(item.id, item.track);

    const state = useMobileEnhancementsStore.getState();
    expect(state.lyricsTrackItemId).toBe(item.id);
    expect(state.syncedLyrics).toEqual([]);
    expect(state.plainLyrics).toBeNull();
    expect(state.lyricsLoading).toBe(false);
  });
});
