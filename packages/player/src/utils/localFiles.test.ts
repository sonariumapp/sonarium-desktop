import '../test/mocks/plugin-fs';

import { remove } from '@tauri-apps/plugin-fs';
import { vi } from 'vitest';

import type { QueueItem } from '@nuclearplayer/model';

import { createMockTrack } from '../test/utils/mockTrack';
import {
  collectLocalFileUrls,
  deleteOrphanedLocalFiles,
  localFileNameFromUrl,
} from './localFiles';

const localItem = (id: string, url: string): QueueItem => ({
  id,
  status: 'idle',
  addedAtIso: new Date().toISOString(),
  track: {
    ...createMockTrack(id),
    source: { provider: 'local', id: url },
    localFile: { fileUri: url },
  },
});

describe('localFiles', () => {
  it('extracts the file name from the loopback stream URL', () => {
    expect(
      localFileNameFromUrl('http://127.0.0.1:9101/local/local-abc.flac'),
    ).toBe('local-abc.flac');
    expect(
      localFileNameFromUrl('http://localhost:9000/local/local-x.mp3?t=1'),
    ).toBe('local-x.mp3');
    expect(localFileNameFromUrl('https://example.com/a.mp3')).toBeNull();
    expect(localFileNameFromUrl(undefined)).toBeNull();
  });

  it('collects file and artwork URLs from a track', () => {
    const track = localItem(
      'a',
      'http://127.0.0.1:9100/local/local-a.flac',
    ).track;
    track.artwork = {
      items: [{ url: 'http://127.0.0.1:9100/local/local-a-cover.jpg' }],
    };

    expect(collectLocalFileUrls(track)).toEqual([
      'http://127.0.0.1:9100/local/local-a.flac',
      'http://127.0.0.1:9100/local/local-a-cover.jpg',
    ]);
  });

  it('deletes only files no remaining item uses', async () => {
    vi.mocked(remove).mockResolvedValue(undefined);
    const removed = localItem('a', 'http://127.0.0.1:9100/local/local-a.flac');
    const kept = localItem('b', 'http://127.0.0.1:9100/local/local-b.flac');

    await deleteOrphanedLocalFiles([removed], [kept]);

    expect(remove).toHaveBeenCalledTimes(1);
    expect(remove).toHaveBeenCalledWith('downloads/local-a.flac', {
      baseDir: expect.anything(),
    });
  });

  it('keeps a file that another queue item still references', async () => {
    vi.mocked(remove).mockClear();
    const url = 'http://127.0.0.1:9100/local/local-shared.flac';
    const removed = localItem('a', url);
    const kept = localItem('b', url);

    await deleteOrphanedLocalFiles([removed], [kept]);

    expect(remove).not.toHaveBeenCalled();
  });
});
