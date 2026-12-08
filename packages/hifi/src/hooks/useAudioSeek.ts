import { RefObject, useEffect, useRef } from 'react';

export const useAudioSeek = (
  audioRef: RefObject<HTMLAudioElement | null>,
  seek: number | undefined,
  seekVersion?: number,
) => {
  const lastSeekRef = useRef<number | undefined>(undefined);
  const lastSeekVersionRef = useRef<number | undefined>(seekVersion);

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio || seek == null) {
      return;
    }

    if (seekVersion !== undefined) {
      if (lastSeekVersionRef.current !== seekVersion) {
        lastSeekVersionRef.current = seekVersion;
        lastSeekRef.current = seek;
        audio.currentTime = seek;
      }
      return;
    }

    const currentTime = audio.currentTime;
    const seekDelta = Math.abs(seek - currentTime);

    if (lastSeekRef.current !== seek && seekDelta > 0.5) {
      audio.currentTime = seek;
    }
    lastSeekRef.current = seek;
  }, [seek, seekVersion, audioRef]);
};
