import { useEffect, useRef } from 'react';

import type { SoundProps } from '@nuclearplayer/hifi';

/**
 * Native Android audio output (Media3/ExoPlayer inside NuclearMediaService).
 *
 * Implements the same prop contract as hifi's <Sound> (HTML5 audio element),
 * but audio itself plays natively: background playback survives activity
 * teardown, audio focus / system media controls are handled by the service.
 * The WebView remains the owner of the queue and of all playback logic.
 */
export const nativePlaybackAvailable = (): boolean =>
  typeof window !== 'undefined' &&
  typeof window.NuclearAndroid?.playbackSetSource === 'function';

export const NativeSound: React.FC<SoundProps> = ({
  src,
  status,
  seek,
  seekVersion,
  volume,
  onTimeUpdate,
  onEnd,
  onCanPlay,
  onError,
}) => {
  const eventsRef = useRef({ onTimeUpdate, onEnd, onCanPlay, onError });
  eventsRef.current = { onTimeUpdate, onEnd, onCanPlay, onError };

  // Load the source whenever the URL or requested start position changes.
  useEffect(() => {
    const android = window.NuclearAndroid;
    if (!android?.playbackSetSource) {
      return;
    }
    android.playbackSetSource(src.url, (src.startPositionSeconds ?? 0) * 1000);
  }, [src.url, src.startPositionSeconds]);

  // Play / pause mirror.
  useEffect(() => {
    const android = window.NuclearAndroid;
    if (!android) {
      return;
    }
    if (status === 'playing') {
      android.playbackPlay?.();
    } else if (status === 'paused' || status === 'stopped') {
      android.playbackPause?.();
    }
  }, [status]);

  // Seek: only fires when the seek command version changes, mirroring hifi.
  const appliedSeekVersionRef = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (
      seekVersion === undefined ||
      seekVersion === appliedSeekVersionRef.current
    ) {
      return;
    }
    appliedSeekVersionRef.current = seekVersion;
    if (seek === undefined || seek < 0) {
      return;
    }
    window.NuclearAndroid?.playbackSeek?.(seek * 1000);
  }, [seekVersion, seek]);

  // Volume (0-100 in props, 0-1 for ExoPlayer).
  useEffect(() => {
    if (volume === undefined) {
      return;
    }
    window.NuclearAndroid?.playbackSetVolume?.(
      Math.max(0, Math.min(100, volume)) / 100,
    );
  }, [volume]);

  // Native playback events -> the same callbacks Sound provides from
  // HTMLAudioElement events.
  useEffect(() => {
    window.__NUCLEAR_NATIVE_PLAYBACK__ = (event) => {
      const handlers = eventsRef.current;
      switch (event.type) {
        case 'ready':
          handlers.onCanPlay?.();
          break;
        case 'ended':
          handlers.onEnd?.();
          break;
        case 'position':
          handlers.onTimeUpdate?.({
            position: (event.positionMs ?? 0) / 1000,
            duration: (event.durationMs ?? 0) / 1000,
          });
          break;
        case 'error':
          handlers.onError?.(
            new Error(event.message || event.code || 'Playback error'),
          );
          break;
      }
    };
    return () => {
      delete window.__NUCLEAR_NATIVE_PLAYBACK__;
    };
  }, []);

  // Release the native player when this source unmounts (new source or route
  // teardown). The service itself keeps running for the system controls.
  useEffect(() => {
    return () => {
      try {
        window.NuclearAndroid?.playbackStop?.();
      } catch {
        // bridge may already be gone during reload
      }
    };
  }, [src.url]);

  return null;
};
