import { invoke } from '@tauri-apps/api/core';
import { waitFor } from '@testing-library/react';

import type { Track } from '@nuclearplayer/model';

import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import {
  initKaraokeAi,
  resetKaraokeAiCoordinator,
  useKaraokeAiStore,
} from './karaokeAi';
import { useMobileEnhancementsStore } from './mobileEnhancements';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}));

vi.mock('sonner', () => ({
  toast: {
    info: vi.fn(),
    success: vi.fn(),
    error: vi.fn(),
  },
}));

const sampleTrack = (id: string, title: string): Track => ({
  id,
  title,
  artists: [{ id: 'artist-1', name: 'Test Artist' }],
  artwork: [],
});

describe('karaokeAi coordinator', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetKaraokeAiCoordinator();
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    useMobileEnhancementsStore.setState({
      karaokeEnabled: false,
      karaokeMode: 'ai',
      karaokeAiModel: 'hq',
    });
    useKaraokeAiStore.setState({
      stage: 'idle',
      percent: 0,
      message: '',
      activeTrackKey: null,
      activeModelId: null,
      originalSrcByTrackKey: {},
      readyUrlByCacheKey: {},
      status: null,
      error: null,
    });
    useQueueStore.getState().clearQueue();
    useSoundStore.setState({
      src: null,
      status: 'stopped',
      seek: 0,
      seekVersion: 0,
      duration: 180,
    });
  });

  afterEach(() => {
    resetKaraokeAiCoordinator();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it('separates track in background, swaps to /karaoke/ wav preserving position, and restores original on A/B toggle', async () => {
    const invokeMock = vi.mocked(invoke);
    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === 'karaoke_ai_status') {
        return {
          runtimeInstalled: true,
          runtimePath: '/tmp/libonnxruntime.so',
          models: [],
          cacheCount: 0,
          cacheBytes: 0,
          activeJobTrackKey: null,
        };
      }
      if (cmd === 'karaoke_ai_separate_track') {
        return {
          filename: 'abc123.wav',
          urlPath: '/karaoke/abc123.wav',
          cached: false,
          modelId: 'hq',
        };
      }
      if (cmd === 'stream_server_port') {
        return 9100;
      }
      if (cmd === 'karaoke_ai_cancel') {
        return undefined;
      }
      return undefined;
    });

    const track = sampleTrack('t-1', 'Sweet Dreams');
    useQueueStore.getState().addToQueue([track]);
    useSoundStore.setState({
      src: { url: 'http://127.0.0.1:9100/local/sweet.m4a', protocol: 'http' },
      status: 'playing',
      seek: 42.5,
      duration: 210,
    });

    initKaraokeAi();
    useMobileEnhancementsStore.getState().setKaraokeEnabled(true);

    await waitFor(() => {
      expect(useSoundStore.getState().src?.url).toBe(
        'http://127.0.0.1:9100/karaoke/abc123.wav',
      );
    });
    expect(useSoundStore.getState().src?.startPositionSeconds).toBe(42.5);
    expect(useSoundStore.getState().seek).toBe(42.5);
    expect(useSoundStore.getState().status).toBe('playing');
    expect(useKaraokeAiStore.getState().stage).toBe('ready');

    // Update playback position, then toggle to real-time DSP mode: restores original source at live timestamp
    useSoundStore.getState().updatePlayback(75.0, 210);
    useMobileEnhancementsStore.getState().setKaraokeMode('realtime');

    await waitFor(() => {
      expect(useSoundStore.getState().src?.url).toBe(
        'http://127.0.0.1:9100/local/sweet.m4a',
      );
    });
    expect(useSoundStore.getState().src?.startPositionSeconds).toBe(75.0);
    expect(useSoundStore.getState().seek).toBe(75.0);

    // Toggling back to AI uses in-memory cached /karaoke/ path immediately without re-invoking backend separation
    const separateCallsBefore = invokeMock.mock.calls.filter(
      ([cmd]) => cmd === 'karaoke_ai_separate_track',
    ).length;
    useMobileEnhancementsStore.getState().setKaraokeMode('ai');

    await waitFor(() => {
      expect(useSoundStore.getState().src?.url).toBe(
        'http://127.0.0.1:9100/karaoke/abc123.wav',
      );
    });
    const separateCallsAfter = invokeMock.mock.calls.filter(
      ([cmd]) => cmd === 'karaoke_ai_separate_track',
    ).length;
    expect(separateCallsAfter).toBe(separateCallsBefore);
  });

  it('cancels previous separation when track changes and falls back gracefully on backend error', async () => {
    const invokeMock = vi.mocked(invoke);
    let rejectFirst!: (err: Error) => void;

    invokeMock.mockImplementation(async (cmd) => {
      if (cmd === 'karaoke_ai_status') {
        return {
          runtimeInstalled: false,
          runtimePath: null,
          models: [],
          cacheCount: 0,
          cacheBytes: 0,
          activeJobTrackKey: null,
        };
      }
      if (cmd === 'karaoke_ai_separate_track') {
        return new Promise((_resolve, reject) => {
          rejectFirst = reject;
        });
      }
      if (cmd === 'karaoke_ai_cancel') {
        return undefined;
      }
      return undefined;
    });

    const t1 = sampleTrack('t-1', 'Track One');
    const t2 = sampleTrack('t-2', 'Track Two');
    useQueueStore.getState().addToQueue([t1, t2]);
    useSoundStore.setState({
      src: { url: 'http://127.0.0.1:9100/local/t1.m4a', protocol: 'http' },
      status: 'playing',
      seek: 10,
      duration: 180,
    });

    initKaraokeAi();
    useMobileEnhancementsStore.getState().setKaraokeEnabled(true);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        'karaoke_ai_separate_track',
        expect.objectContaining({ modelId: 'hq' }),
      );
    });

    // Skip to next track while separation is pending -> triggers backend cancellation
    useQueueStore.getState().goToNext();
    useSoundStore.setState({
      src: { url: 'http://127.0.0.1:9100/local/t2.m4a', protocol: 'http' },
      status: 'playing',
      seek: 0,
      duration: 200,
    });

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('karaoke_ai_cancel');
    });

    // Backend failure leaves playback intact on real-time LR4 fallback
    rejectFirst(new Error('network timeout'));
    await waitFor(() => {
      expect(useKaraokeAiStore.getState().stage).toBe('error');
    });
    expect(useSoundStore.getState().src?.url).toBe(
      'http://127.0.0.1:9100/local/t2.m4a',
    );
  });
});
