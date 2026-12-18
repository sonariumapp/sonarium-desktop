import type { FC, PropsWithChildren } from 'react';
import { useCallback, useEffect, useMemo } from 'react';

import { LoggerProvider, Sound, SoundError } from '@nuclearplayer/hifi';
import type { TFunction } from '@nuclearplayer/i18n';
import { useTranslation } from '@nuclearplayer/i18n';

import { useCoreSetting } from '../hooks/useCoreSetting';
import { recordDiagnosticFailure } from '../services/diagnostics';
import { eventBus } from '../services/eventBus';
import { Logger } from '../services/logger';
import {
  disposeActiveDspGraph,
  syncAudioElementDsp,
} from '../services/mobileEnhancements';
import { playbackManager } from '../services/playback';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import { errorMessage } from '../utils/errorMessage';
import { isLinuxWebKitRuntime } from '../utils/runtime';
import { nativePlaybackAvailable, NativeSound } from './NativeSound';

const describePlaybackError = (error: Error, t: TFunction): string => {
  if (error instanceof SoundError) {
    return t(`errors.hifi.${error.code}`, { details: error.details });
  }
  return errorMessage(error);
};

export const SoundProvider: FC<PropsWithChildren> = ({ children }) => {
  const { t } = useTranslation('streaming');
  const { src, status, seek, seekVersion, seekTarget, seekTargetUrl } =
    useSoundStore();
  const [crossfadeMs] = useCoreSetting<number>('playback.crossfadeMs');
  const preload: HTMLAudioElement['preload'] = 'auto';
  const crossOrigin = '' as const;
  const [volume01] = useCoreSetting<number>('playback.volume');
  const [nativeAudio] = useCoreSetting<boolean>('playback.nativeAudio');
  const useNativeEngine = Boolean(nativeAudio) && nativePlaybackAvailable();
  const [muted] = useCoreSetting<boolean>('playback.muted');
  const volumePercent = muted ? 0 : Math.round((volume01 ?? 1) * 100);
  const remountOnSeek = isLinuxWebKitRuntime();
  const soundKey = src
    ? remountOnSeek
      ? `${src.url}#${seekVersion}`
      : src.url
    : undefined;

  const effectiveSrc = useMemo(() => {
    if (!src) {
      return null;
    }
    if (
      remountOnSeek &&
      seekTarget !== undefined &&
      seekTargetUrl === src.url
    ) {
      return { ...src, startPositionSeconds: seekTarget };
    }
    return src;
  }, [src, remountOnSeek, seekTarget, seekTargetUrl]);

  useEffect(() => {
    LoggerProvider.init(Logger.streaming);
  }, []);

  useEffect(() => {
    if (crossfadeMs !== undefined) {
      useSoundStore.getState().setCrossfadeMs(crossfadeMs);
    }
  }, [crossfadeMs]);

  useEffect(() => {
    if (soundKey) {
      syncAudioElementDsp();
    }
    return () => {
      disposeActiveDspGraph();
    };
  }, [soundKey]);

  const handleTimeUpdate = useCallback(
    ({ position, duration }: { position: number; duration: number }) => {
      useSoundStore.getState().updatePlayback(position, duration);
    },
    [],
  );

  const handleEnd = useCallback(() => {
    playbackManager.finishTrack();
  }, []);

  const handleCanPlay = useCallback(() => {
    playbackManager.sourceReady();
  }, []);

  const handleSourceInvalid = useCallback(() => {
    const currentTrack = useQueueStore.getState().getCurrentItem()?.track;
    if (currentTrack) {
      eventBus.emit('streamSourceInvalid', currentTrack);
    }
  }, []);

  const handleError = useCallback(
    (error: Error) => {
      const message = describePlaybackError(error, t);
      Logger.streaming.error(`Playback error: ${message}`);
      recordDiagnosticFailure({
        kind: 'playback',
        code: error instanceof SoundError ? error.code : error.name,
        message,
      });
      playbackManager.sourceFailed(message);
    },
    [t],
  );

  return (
    <>
      {effectiveSrc && soundKey && useNativeEngine && (
        <NativeSound
          key={soundKey}
          src={effectiveSrc}
          status={status}
          seek={seek}
          seekVersion={seekVersion}
          volume={volumePercent}
          preload={preload}
          crossOrigin={crossOrigin}
          onTimeUpdate={handleTimeUpdate}
          onEnd={handleEnd}
          onCanPlay={handleCanPlay}
          onError={handleError}
        />
      )}
      {effectiveSrc && soundKey && !useNativeEngine && (
        <Sound
          key={soundKey}
          src={effectiveSrc}
          status={status}
          seek={seek}
          seekVersion={seekVersion}
          volume={volumePercent}
          preload={preload}
          crossOrigin={crossOrigin}
          onTimeUpdate={handleTimeUpdate}
          onEnd={handleEnd}
          onCanPlay={handleCanPlay}
          onError={handleError}
          onSourceInvalid={handleSourceInvalid}
        />
      )}
      {children}
    </>
  );
};
