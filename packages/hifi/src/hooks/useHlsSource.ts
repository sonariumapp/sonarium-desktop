import Hls from 'hls.js';
import { RefObject, useEffect, useRef } from 'react';

import { LoggerProvider } from '../LoggerProvider';
import { SoundError } from '../SoundError';
import { AudioSource } from '../types';

const canPlayNativeHls = (audio: HTMLAudioElement): boolean =>
  audio.canPlayType('application/vnd.apple.mpegurl') !== '';

type UseHlsSourceOptions = {
  onError?: (error: Error) => void;
  onSourceInvalid?: () => void;
};

export const useHlsSource = (
  audioRef: RefObject<HTMLAudioElement | null>,
  src: AudioSource,
  { onError, onSourceInvalid }: UseHlsSourceOptions = {},
) => {
  const hlsRef = useRef<Hls | null>(null);
  const prevUrl = useRef<string | null>(null);
  const onErrorRef = useRef(onError);
  const onSourceInvalidRef = useRef(onSourceInvalid);
  onErrorRef.current = onError;
  onSourceInvalidRef.current = onSourceInvalid;

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) {
      return;
    }
    if (src.protocol !== 'hls') {
      if (hlsRef.current) {
        hlsRef.current.destroy();
        hlsRef.current = null;
      }
      return;
    }
    if (src.url === prevUrl.current) {
      return;
    }
    prevUrl.current = src.url;

    if (hlsRef.current) {
      // Means we have a new URL and need to destroy the old HLS instance
      hlsRef.current.destroy();
      hlsRef.current = null;
    }

    if (Hls.isSupported()) {
      // Use hls.js wherever MSE is available (Chrome, Chromium,
      // WebView2, Firefox, etc.). Chrome 147+ returns "maybe" for the native
      // HLS canPlayType check, but its built-in HLS demuxer is broken and
      // throws DEMUXER_ERROR_COULD_NOT_PARSE, so hls.js must take priority.
      // First reported on Discord
      // Reference: https://github.com/video-dev/hls.js/issues/7827
      // hls.js defaults keep every appended segment behind the playhead
      // (backBufferLength: Infinity), so long streams grow without bound.
      // A finite back buffer lets hls.js trim what it already played.
      // testBandwidth: false skips the "start at the lowest rendition and
      // ramp up" bitrate test. Audio streams are a few hundred kbps at most,
      // so ABR's default 500kbps estimate already starts at the top
      // rendition; without this the first seconds of every track play at
      // the lowest quality, which is audible on Bluetooth.
      const hls = new Hls({ backBufferLength: 90, testBandwidth: false });
      // MSE-fed audio never fires the element's own 'error' event, so
      // without this listener a fatal hls.js failure froze the player with
      // no report and no recovery. Fatal failures route the same way the
      // MSE controller routes them: unreachable streams go to stream
      // recovery, decode failures get one in-place recovery attempt, and
      // anything left surfaces as a SoundError.
      let reported = false;
      let mediaRecoveryAttempted = false;
      hls.on(Hls.Events.ERROR, (_event, data) => {
        if (!data.fatal) {
          // hls.js retries non-fatal errors internally; keep a log line so
          // WebView-only failures can be diagnosed via chrome://inspect.
          void LoggerProvider.get()?.warn(`[HLS] ${data.type} ${data.details}`);
          return;
        }
        if (reported) {
          return;
        }
        if (data.type === Hls.ErrorTypes.NETWORK_ERROR) {
          reported = true;
          void LoggerProvider.get()?.warn(
            `[HLS] fatal ${data.type} ${data.details}; invalidating source`,
          );
          // Stream recovery re-sets the same URL in a new src object, and
          // the effect skips runs whose URL matches prevUrl. Clear it so
          // the next run rebuilds instead of keeping this dead instance.
          prevUrl.current = null;
          onSourceInvalidRef.current?.();
          return;
        }
        if (
          data.type === Hls.ErrorTypes.MEDIA_ERROR &&
          !mediaRecoveryAttempted
        ) {
          mediaRecoveryAttempted = true;
          void LoggerProvider.get()?.warn(
            `[HLS] fatal ${data.type} ${data.details}; recovering`,
          );
          hls.recoverMediaError();
          return;
        }
        reported = true;
        void LoggerProvider.get()?.error(
          `[HLS] fatal ${data.type} ${data.details}`,
        );
        // The reported instance is dead; let a later run with the same
        // URL rebuild instead of reusing it.
        prevUrl.current = null;
        onErrorRef.current?.(
          new SoundError(
            data.type === Hls.ErrorTypes.MEDIA_ERROR
              ? 'unsupportedFormat'
              : 'loadFailed',
            data.details,
          ),
        );
      });
      hls.attachMedia(audio);
      hls.loadSource(src.url);
      hlsRef.current = hls;
    } else if (canPlayNativeHls(audio)) {
      // Fallback: native HLS for environments where hls.js can't run but the
      // browser handles HLS natively (Safari / iOS WebKit).
      // WebKit has a known quirk where assigning a new HLS URL to an audio
      // element that already has one loaded leaves it in a half-broken state:
      // loadstart fires but canplay never does, so playback silently stalls.
      // Fully reset the element before assigning the new URL.
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      audio.src = src.url;
      audio.load();
    }
  }, [src, audioRef]);

  useEffect(() => {
    return () => {
      prevUrl.current = null;
      if (hlsRef.current) {
        hlsRef.current.destroy();
        hlsRef.current = null;
      }
    };
  }, []);
};
