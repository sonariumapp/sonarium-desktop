import { RefObject, useEffect } from 'react';

import { AudioSource } from '../types';

const HAVE_METADATA = 1;

export const useStartPosition = (
  audioRef: RefObject<HTMLAudioElement | null>,
  src: AudioSource,
  onApplied?: () => void,
) => {
  const { url, protocol, startPositionSeconds } = src;

  useEffect(() => {
    // MseSession owns startPositionSeconds for MSE so loadedmetadata does not
    // issue a premature seek before initial media segments are appended.
    if (protocol === 'mse') {
      return;
    }

    const audio = audioRef.current;
    if (
      !audio ||
      startPositionSeconds === undefined ||
      !Number.isFinite(startPositionSeconds) ||
      startPositionSeconds <= 0
    ) {
      onApplied?.();
      return;
    }

    const applyStartPosition = () => {
      audio.currentTime = startPositionSeconds;
      onApplied?.();
    };

    if (audio.readyState >= HAVE_METADATA) {
      applyStartPosition();
      return;
    }

    audio.addEventListener('loadedmetadata', applyStartPosition, {
      once: true,
    });
    return () => {
      audio.removeEventListener('loadedmetadata', applyStartPosition);
    };
  }, [url, protocol, startPositionSeconds, audioRef, onApplied]);
};
