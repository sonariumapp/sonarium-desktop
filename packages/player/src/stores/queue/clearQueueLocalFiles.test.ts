import { remove } from '@tauri-apps/plugin-fs';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { QueueItem, Track } from '@nuclearplayer/model';

import { createMockTrack } from '../../test/utils/mockTrack';
import { useQueueStore } from './queueStore';

vi.mock('@tauri-apps/plugin-fs', () => ({
  BaseDirectory: { AppData: '/home/user/.local/share/com.nuclearplayer' },
  remove: vi.fn(),
}));

const localTrack = (title: string): Track => {
  const track = createMockTrack(title);
  const url = `http://127.0.0.1:9100/local/local-${title.toLowerCase()}.flac`;
  return {
    ...track,
    source: { provider: 'local', id: url },
    localFile: { fileUri: url },
    streamCandidates: [
      {
        id: url,
        title,
        failed: false,
        source: { provider: 'local', id: url },
        stream: {
          url,
          protocol: 'http',
          source: { provider: 'local', id: url },
        },
      },
    ],
  };
};

const resetQueue = () => {
  useQueueStore.setState({
    items: [],
    currentIndex: 0,
    playOrder: [],
    playCursor: 0,
    playNextTailId: null,
    isReady: true,
    isLoading: false,
  });
};

describe('queue cleanup keeps imported local files', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetQueue();
  });

  it('does not delete an imported file when removing a queue row', () => {
    useQueueStore.getState().addToQueue([localTrack('Song')]);
    const item: QueueItem = useQueueStore.getState().items[0];

    useQueueStore.getState().removeByIds([item.id]);

    expect(useQueueStore.getState().items).toHaveLength(0);
    expect(remove).not.toHaveBeenCalled();
  });

  it('does not delete imported files after clearing the queue', async () => {
    vi.useFakeTimers();
    try {
      useQueueStore.getState().addToQueue([localTrack('Song')]);
      useQueueStore.getState().clearQueue();
      await vi.advanceTimersByTimeAsync(2500);

      expect(useQueueStore.getState().items).toHaveLength(0);
      expect(remove).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});
