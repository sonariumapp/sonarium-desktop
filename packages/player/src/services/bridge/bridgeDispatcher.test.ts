import { beforeEach, describe, expect, it } from 'vitest';

import type { Track } from '@nuclearplayer/model';

import {
  getTrackDownloadKey,
  useDownloadStore,
} from '../../stores/downloadStore';
import { dispatch } from './bridgeDispatcher';

const makeTrack = (artist: string, title: string): Track => ({
  title,
  artists: [{ name: artist, roles: [] }],
  source: { provider: 'spotify', id: `${artist}-${title}` },
});

describe('dispatch Downloads API', () => {
  beforeEach(() => {
    useDownloadStore.setState({
      items: {},
      downloadingKeys: {},
      downloadStates: {},
      cancelledKeys: {},
      batchCancelRequested: false,
      isBatchDownloading: false,
      batchProgress: null,
    });
  });

  it('returns a sanitized download snapshot', async () => {
    const track = makeTrack('Trivium', 'Rain');
    const key = getTrackDownloadKey(track);

    useDownloadStore.setState({
      items: {
        [key]: {
          key,
          fileName: `${key}.m4a`,
          title: track.title,
          artist: 'Trivium',
          durationMs: 163000,
          container: 'm4a',
          downloadedAtIso: '2026-12-05T00:00:00.000Z',
        },
      },
      downloadStates: {
        [key]: {
          phase: 'failed',
          track,
          error: 'stream unavailable',
          startedAtIso: '2026-12-05T00:00:00.000Z',
        },
      },
    });

    const snapshot = (await dispatch('Downloads.snapshot', {})) as {
      items: unknown[];
      states: Array<{
        key: string;
        phase: string;
        track: { title: string; artists: string[] };
      }>;
    };

    expect(snapshot.items).toHaveLength(1);
    expect(snapshot.states).toHaveLength(1);
    expect(snapshot.states[0]?.key).toBe(key);
    expect(snapshot.states[0]?.phase).toBe('failed');
    expect(snapshot.states[0]?.track.title).toBe('Rain');
    expect(snapshot.states[0]?.track.artists).toEqual(['Trivium']);
  });

  it('requires a key when removing a download', async () => {
    await expect(dispatch('Downloads.remove', {})).rejects.toThrow(
      "Missing parameter 'key' of Downloads.remove.",
    );
  });
});
