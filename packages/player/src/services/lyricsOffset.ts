// Lyrics offset is owned by the lyrics view, but the Android media bridge
// needs the currently applied value for the `lyrics.offset_ms` session extra.
let offsetMs = 0;
const listeners = new Set<(value: number) => void>();

export const getLyricsOffsetMs = (): number => offsetMs;

export const setLyricsOffsetMs = (value: number): void => {
  offsetMs = value;
  listeners.forEach((listener) => listener(value));
};

export const resetLyricsOffsetMs = (): void => {
  setLyricsOffsetMs(0);
};

export const onLyricsOffsetChange = (
  listener: (value: number) => void,
): (() => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};
