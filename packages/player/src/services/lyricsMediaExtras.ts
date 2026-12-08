import type { Lyrics } from '@nuclearplayer/model';

export type MediaLyrics = {
  lrc: string;
  plain: string;
};

const lineText = (line: { segments: { text: string }[] }): string =>
  line.segments
    .map((segment) => segment.text)
    .join('')
    .trim();

const timestamp = (ms: number): string => {
  const total = Math.max(0, Math.round(ms));
  const minutes = Math.floor(total / 60000)
    .toString()
    .padStart(2, '0');
  const seconds = Math.floor((total % 60000) / 1000)
    .toString()
    .padStart(2, '0');
  const centiseconds = Math.floor((total % 1000) / 10)
    .toString()
    .padStart(2, '0');
  return `[${minutes}:${seconds}.${centiseconds}]`;
};

/**
 * Serialize lyrics for the Android media session extras:
 * `lyrics.lrc` (`[mm:ss.xx]` lines) for synced lyrics, `lyrics.plain` for
 * unsynced text. Instrumental and missing lyrics produce empty strings.
 */
export const mediaLyricsFrom = (
  lyrics: Lyrics | null | undefined,
): MediaLyrics => {
  if (!lyrics || lyrics.type === 'instrumental') {
    return { lrc: '', plain: '' };
  }

  const plain = lyrics.sections
    .flatMap((section) => section.lines.map(lineText))
    .filter((line) => line.length > 0)
    .join('\n');

  if (lyrics.type === 'plain') {
    return { lrc: '', plain };
  }

  const lrc = lyrics.sections
    .flatMap((section) => section.lines)
    .map((line) => `${timestamp(line.startMs)}${lineText(line)}`)
    .join('\n');

  return { lrc, plain };
};
