import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { toast } from 'sonner';
import { create } from 'zustand';

import type { AudioSource } from '@nuclearplayer/hifi';

import { getTrackDownloadKey } from '../stores/downloadStore';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import {
  isAiInstrumentalUrl,
  useMobileEnhancementsStore,
  type KaraokeAiModel,
} from './mobileEnhancements';

export type KaraokeModelInfo = {
  id: string;
  name: string;
  description: string;
  sizeBytes: number;
  installed: boolean;
};

export type KaraokeAiStatus = {
  runtimeInstalled: boolean;
  runtimePath: string | null;
  models: KaraokeModelInfo[];
  cacheCount: number;
  cacheBytes: number;
  activeJobTrackKey: string | null;
};

export type KaraokeSeparateResult = {
  filename: string;
  urlPath: string;
  cached: boolean;
  modelId: string;
};

export type KaraokeProgressEvent = {
  trackKey: string;
  modelId: string;
  stage: string;
  percent: number;
  message: string;
};

type KaraokeAiState = {
  stage: string;
  percent: number;
  message: string;
  activeTrackKey: string | null;
  activeModelId: string | null;
  originalSrcByTrackKey: Record<string, AudioSource>;
  readyUrlByCacheKey: Record<string, string>;
  status: KaraokeAiStatus | null;
  error: string | null;
  refreshStatus: () => Promise<KaraokeAiStatus | null>;
  ensureReady: (modelId: KaraokeAiModel) => Promise<KaraokeAiStatus | null>;
  cancelSeparation: () => Promise<void>;
  clearCache: () => Promise<number>;
};

export const isTauriRuntime = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let cachedStreamPort: number | null = null;

const getStreamServerPort = async (): Promise<number> => {
  if (cachedStreamPort !== null) {
    return cachedStreamPort;
  }
  const port = await invoke<number>('stream_server_port');
  cachedStreamPort = port;
  return port;
};

const readCurrentPlaybackSeconds = (): number => {
  if (typeof document !== 'undefined') {
    const audio = document.querySelector('audio');
    if (audio && Number.isFinite(audio.currentTime) && audio.currentTime >= 0) {
      return audio.currentTime;
    }
  }
  const storeSeek = useSoundStore.getState().seek;
  return Number.isFinite(storeSeek) && storeSeek >= 0 ? storeSeek : 0;
};

const swapSoundSrcPreservingPosition = (
  nextSrc: AudioSource,
  pos: number,
): void => {
  useSoundStore.setState((prev) => ({
    src: { ...nextSrc, startPositionSeconds: pos },
    seek: pos,
    seekTarget: undefined,
    seekTargetUrl: null,
    duration: prev.duration,
  }));
};

export const useKaraokeAiStore = create<KaraokeAiState>((set) => ({
  stage: 'idle',
  percent: 0,
  message: '',
  activeTrackKey: null,
  activeModelId: null,
  originalSrcByTrackKey: {},
  readyUrlByCacheKey: {},
  status: null,
  error: null,

  refreshStatus: async () => {
    if (!isTauriRuntime()) {
      return null;
    }
    try {
      const status = await invoke<KaraokeAiStatus>('karaoke_ai_status');
      set({ status });
      return status;
    } catch {
      return null;
    }
  },

  ensureReady: async (modelId) => {
    if (!isTauriRuntime()) {
      return null;
    }
    try {
      set({
        stage: 'downloading_model',
        percent: 0,
        message: 'Preparing AI Karaoke engine...',
        activeModelId: modelId,
        error: null,
      });
      const status = await invoke<KaraokeAiStatus>('karaoke_ai_ensure_ready', {
        modelId,
      });
      set({ status, stage: 'idle', percent: 0, message: '', error: null });
      return status;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      set({ stage: 'error', percent: 0, message: msg, error: msg });
      return null;
    }
  },

  cancelSeparation: async () => {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      await invoke('karaoke_ai_cancel');
    } catch {
      // ignore cancellation failure when idle
    }
    set({
      stage: 'idle',
      percent: 0,
      message: '',
      activeTrackKey: null,
    });
  },

  clearCache: async () => {
    if (!isTauriRuntime()) {
      return 0;
    }
    const removedBytes = await invoke<number>('karaoke_ai_clear_cache');
    set({ readyUrlByCacheKey: {} });
    await useKaraokeAiStore.getState().refreshStatus();
    return removedBytes;
  },
}));

let coordinatorCleanup: (() => void) | null = null;

export const resetKaraokeAiCoordinator = (): void => {
  coordinatorCleanup?.();
  coordinatorCleanup = null;
  cachedStreamPort = null;
};

export const initKaraokeAi = (): (() => void) => {
  if (coordinatorCleanup) {
    return coordinatorCleanup;
  }

  let unlistenProgress: UnlistenFn | null = null;
  let inFlightCacheKey: string | null = null;
  let lastItemId: string | null = null;
  let disposed = false;

  const cancelInFlight = () => {
    if (!inFlightCacheKey) {
      return;
    }
    inFlightCacheKey = null;
    if (isTauriRuntime()) {
      void invoke('karaoke_ai_cancel').catch(() => {});
    }
    useKaraokeAiStore.setState({
      stage: 'idle',
      percent: 0,
      message: '',
      activeTrackKey: null,
    });
  };

  const evaluate = () => {
    if (disposed) {
      return;
    }

    const currentItem = useQueueStore.getState().getCurrentItem();
    const { src } = useSoundStore.getState();
    const { karaokeEnabled, karaokeMode, karaokeAiModel } =
      useMobileEnhancementsStore.getState();

    if (!currentItem) {
      lastItemId = null;
      cancelInFlight();
      return;
    }

    const trackKey = getTrackDownloadKey(currentItem.track);
    const cacheKey = `${trackKey}::${karaokeAiModel}`;

    if (lastItemId && lastItemId !== currentItem.id) {
      cancelInFlight();
    }
    lastItemId = currentItem.id;

    if (src && !isAiInstrumentalUrl(src.url)) {
      const existing =
        useKaraokeAiStore.getState().originalSrcByTrackKey[trackKey];
      if (existing?.url !== src.url || existing?.protocol !== src.protocol) {
        useKaraokeAiStore.setState((state) => ({
          originalSrcByTrackKey: {
            ...state.originalSrcByTrackKey,
            [trackKey]: src,
          },
        }));
      }
    }

    if (!karaokeEnabled || karaokeMode !== 'ai') {
      cancelInFlight();
      if (src && isAiInstrumentalUrl(src.url)) {
        const orig =
          useKaraokeAiStore.getState().originalSrcByTrackKey[trackKey];
        if (orig) {
          swapSoundSrcPreservingPosition(orig, readCurrentPlaybackSeconds());
        }
      }
      return;
    }

    if (!isTauriRuntime() || !src) {
      return;
    }

    const aiState = useKaraokeAiStore.getState();
    const cachedUrlPath = aiState.readyUrlByCacheKey[cacheKey];

    if (cachedUrlPath) {
      if (isAiInstrumentalUrl(src.url) && src.url.endsWith(cachedUrlPath)) {
        if (aiState.stage !== 'ready') {
          useKaraokeAiStore.setState({
            stage: 'ready',
            percent: 100,
            message: 'AI Instrumental active',
            activeTrackKey: trackKey,
            activeModelId: karaokeAiModel,
            error: null,
          });
        }
        return;
      }

      const targetItemId = currentItem.id;
      void getStreamServerPort()
        .then((port) => {
          if (disposed) {
            return;
          }
          const latestItem = useQueueStore.getState().getCurrentItem();
          const latestEnh = useMobileEnhancementsStore.getState();
          if (
            latestItem?.id !== targetItemId ||
            !latestEnh.karaokeEnabled ||
            latestEnh.karaokeMode !== 'ai' ||
            latestEnh.karaokeAiModel !== karaokeAiModel
          ) {
            return;
          }
          swapSoundSrcPreservingPosition(
            {
              url: `http://127.0.0.1:${port}${cachedUrlPath}`,
              protocol: 'http',
              mimeType: 'audio/wav',
            },
            readCurrentPlaybackSeconds(),
          );
          useKaraokeAiStore.setState({
            stage: 'ready',
            percent: 100,
            message: 'AI Instrumental active',
            activeTrackKey: trackKey,
            activeModelId: karaokeAiModel,
            error: null,
          });
        })
        .catch(() => {});
      return;
    }

    const origSrc = isAiInstrumentalUrl(src.url)
      ? aiState.originalSrcByTrackKey[trackKey]
      : src;
    if (!origSrc?.url) {
      return;
    }

    if (inFlightCacheKey === cacheKey) {
      return;
    }
    if (inFlightCacheKey !== null) {
      cancelInFlight();
    }

    inFlightCacheKey = cacheKey;
    const targetItemId = currentItem.id;
    const targetModel = karaokeAiModel;

    useKaraokeAiStore.setState({
      stage: 'decoding',
      percent: 2,
      message: 'Preparing AI Studio Karaoke...',
      activeTrackKey: trackKey,
      activeModelId: targetModel,
      error: null,
    });

    void invoke<KaraokeSeparateResult>('karaoke_ai_separate_track', {
      trackKey,
      sourceUrl: origSrc.url,
      modelId: targetModel,
    })
      .then(async (res) => {
        if (inFlightCacheKey === cacheKey) {
          inFlightCacheKey = null;
        }
        useKaraokeAiStore.setState((state) => ({
          readyUrlByCacheKey: {
            ...state.readyUrlByCacheKey,
            [cacheKey]: res.urlPath,
          },
        }));
        void useKaraokeAiStore.getState().refreshStatus();

        if (disposed) {
          return;
        }
        const latestItem = useQueueStore.getState().getCurrentItem();
        const latestEnh = useMobileEnhancementsStore.getState();
        if (
          latestItem?.id !== targetItemId ||
          !latestEnh.karaokeEnabled ||
          latestEnh.karaokeMode !== 'ai' ||
          latestEnh.karaokeAiModel !== targetModel
        ) {
          return;
        }

        const port = await getStreamServerPort();
        if (disposed) {
          return;
        }
        const checkAgainItem = useQueueStore.getState().getCurrentItem();
        const checkAgainEnh = useMobileEnhancementsStore.getState();
        if (
          checkAgainItem?.id !== targetItemId ||
          !checkAgainEnh.karaokeEnabled ||
          checkAgainEnh.karaokeMode !== 'ai' ||
          checkAgainEnh.karaokeAiModel !== targetModel
        ) {
          return;
        }

        swapSoundSrcPreservingPosition(
          {
            url: `http://127.0.0.1:${port}${res.urlPath}`,
            protocol: 'http',
            mimeType: 'audio/wav',
          },
          readCurrentPlaybackSeconds(),
        );
        useKaraokeAiStore.setState({
          stage: 'ready',
          percent: 100,
          message: 'AI Instrumental active',
          activeTrackKey: trackKey,
          activeModelId: targetModel,
          error: null,
        });
        toast.success('✨ AI Studio Karaoke active', {
          id: 'karaoke-ai-state',
          duration: 2400,
        });
      })
      .catch((err) => {
        if (inFlightCacheKey === cacheKey) {
          inFlightCacheKey = null;
        }
        const msg = err instanceof Error ? err.message : String(err);
        if (msg === 'Cancelled') {
          useKaraokeAiStore.setState({
            stage: 'idle',
            percent: 0,
            message: '',
          });
          return;
        }
        useKaraokeAiStore.setState({
          stage: 'error',
          percent: 0,
          message: msg,
          error: msg,
        });
        toast.error(
          `AI Karaoke unavailable (${msg}) — using Instant Real-Time DSP`,
          {
            id: 'karaoke-ai-state',
            duration: 3800,
          },
        );
      });
  };

  if (isTauriRuntime()) {
    void listen<KaraokeProgressEvent>('karaoke-ai-progress', (event) => {
      if (disposed) {
        return;
      }
      const payload = event.payload;
      useKaraokeAiStore.setState({
        stage: payload.stage,
        percent: payload.percent,
        message: payload.message,
        activeTrackKey: payload.trackKey || null,
        activeModelId: payload.modelId || null,
      });
    }).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        unlistenProgress = unlisten;
      }
    });
    void useKaraokeAiStore.getState().refreshStatus();
  }

  let prevKey = '';
  const maybeEvaluate = () => {
    const itemId = useQueueStore.getState().getCurrentItem()?.id ?? '';
    const srcUrl = useSoundStore.getState().src?.url ?? '';
    const enh = useMobileEnhancementsStore.getState();
    const key = `${enh.karaokeEnabled}:${enh.karaokeMode}:${enh.karaokeAiModel}:${itemId}:${srcUrl}`;
    if (key !== prevKey) {
      prevKey = key;
      evaluate();
    }
  };

  const unsubEnh = useMobileEnhancementsStore.subscribe(maybeEvaluate);
  const unsubSound = useSoundStore.subscribe(maybeEvaluate);
  const unsubQueue = useQueueStore.subscribe(maybeEvaluate);

  maybeEvaluate();

  coordinatorCleanup = () => {
    disposed = true;
    unsubEnh();
    unsubSound();
    unsubQueue();
    unlistenProgress?.();
    unlistenProgress = null;
  };

  return coordinatorCleanup;
};
