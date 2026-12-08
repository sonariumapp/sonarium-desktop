import { RefObject, useEffect, useRef } from 'react';

import { SoundStatus } from '../types';

export const usePlaybackStatus = (
  audioRef: RefObject<HTMLAudioElement | null>,
  status: SoundStatus,
  srcUrl: string,
  onError?: (error: Error) => void,
) => {
  const activeSrcRef = useRef(srcUrl);
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) {
      return;
    }

    let cancelled = false;
    let playPending = false;

    const tryPlay = () => {
      if (cancelled || playPending) {
        return;
      }
      if (!audio.paused && !audio.ended) {
        return;
      }
      activeSrcRef.current = srcUrl;
      // play() before readyState >= HAVE_FUTURE_DATA is valid: the browser
      // waits for data. Gating this on srcChanged/readyState dropped the
      // first play after a source swap because canplay had already fired.
      const playPromise = audio.play();
      if (playPromise && typeof playPromise.then === 'function') {
        playPending = true;
        playPromise.then(
          () => {
            playPending = false;
            if (cancelled) {
              audio.pause();
            }
          },
          (err: DOMException) => {
            playPending = false;
            if (
              cancelled ||
              err.name === 'AbortError' ||
              err.name === 'NotSupportedError'
            ) {
              return;
            }
            onErrorRef.current?.(err);
          },
        );
      }
    };

    switch (status) {
      case 'playing': {
        tryPlay();
        const onCanPlay = () => tryPlay();
        audio.addEventListener('canplay', onCanPlay);
        audio.addEventListener('loadeddata', onCanPlay);
        audio.addEventListener('seeked', onCanPlay);
        return () => {
          cancelled = true;
          audio.removeEventListener('canplay', onCanPlay);
          audio.removeEventListener('loadeddata', onCanPlay);
          audio.removeEventListener('seeked', onCanPlay);
        };
      }
      case 'paused': {
        audio.pause();
        return () => {
          cancelled = true;
        };
      }
      case 'stopped': {
        audio.pause();
        audio.currentTime = 0;
        return () => {
          cancelled = true;
        };
      }
    }
  }, [status, srcUrl, audioRef]);
};
