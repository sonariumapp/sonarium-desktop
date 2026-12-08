import { describe, expect, it } from 'vitest';

import type { Lyrics } from '@nuclearplayer/model';

import { mediaLyricsFrom } from './lyricsMediaExtras';

const plainLyrics: Lyrics = {
  type: 'plain',
  metadata: {},
  sections: [
    {
      lines: [
        { segments: [{ text: 'First line' }] },
        { segments: [{ text: 'Second line' }] },
      ],
    },
  ],
};

const syncedLyrics: Lyrics = {
  type: 'lineSynced',
  metadata: {},
  sections: [
    {
      lines: [
        { segments: [{ text: 'First line' }], startMs: 1000, endMs: 2000 },
        { segments: [{ text: 'Second line' }], startMs: 61230, endMs: 62000 },
      ],
    },
  ],
};

const wordSyncedLyrics: Lyrics = {
  type: 'wordSynced',
  metadata: {},
  sections: [
    {
      lines: [
        {
          segments: [
            { text: 'Word ', startMs: 0, endMs: 400 },
            { text: 'synced', startMs: 400, endMs: 900 },
          ],
          startMs: 0,
          endMs: 900,
        },
      ],
    },
  ],
};

describe('mediaLyricsFrom', () => {
  it('sends plain lyrics only when there are no timestamps', () => {
    expect(mediaLyricsFrom(plainLyrics)).toEqual({
      lrc: '',
      plain: 'First line\nSecond line',
    });
  });

  it('builds LRC lines with [mm:ss.xx] timestamps', () => {
    expect(mediaLyricsFrom(syncedLyrics)).toEqual({
      lrc: '[00:01.00]First line\n[01:01.23]Second line',
      plain: 'First line\nSecond line',
    });
  });

  it('flattens word-synced segments into line-level LRC', () => {
    expect(mediaLyricsFrom(wordSyncedLyrics)).toEqual({
      lrc: '[00:00.00]Word synced',
      plain: 'Word synced',
    });
  });

  it('clears the extras for instrumental or missing lyrics', () => {
    expect(
      mediaLyricsFrom({
        type: 'instrumental',
        metadata: {},
      }),
    ).toEqual({ lrc: '', plain: '' });
    expect(mediaLyricsFrom(null)).toEqual({ lrc: '', plain: '' });
    expect(mediaLyricsFrom(undefined)).toEqual({ lrc: '', plain: '' });
  });

  it('clamps negative timestamps to zero', () => {
    const synced: Lyrics = {
      type: 'lineSynced',
      metadata: {},
      sections: [
        {
          lines: [{ segments: [{ text: 'Start' }], startMs: -500, endMs: 100 }],
        },
      ],
    };
    expect(mediaLyricsFrom(synced).lrc).toBe('[00:00.00]Start');
  });
});
