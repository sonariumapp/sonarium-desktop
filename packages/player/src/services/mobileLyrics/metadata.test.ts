import { describe, expect, it } from 'vitest';

import { createTrack } from '../../test/fixtures/queue';
import {
  artistMatches,
  buildLyricsTarget,
  cleanArtistForLookup,
  cleanMetadataForLookup,
  cleanTitleForOvh,
  pickBestMatch,
  titleMatches,
} from './metadata';

describe('cleanMetadataForLookup', () => {
  it('drops youtube decoration and edition markers', () => {
    expect(cleanMetadataForLookup('Song | Official Lyric Video')).toBe('Song');
    expect(cleanMetadataForLookup('Song (Official Video)')).toBe('Song');
    expect(cleanMetadataForLookup('Song (Remastered 2009)')).toBe('Song');
    expect(cleanMetadataForLookup('Song - 2019 Remaster')).toBe('Song');
    expect(cleanMetadataForLookup('Song feat. Other Artist')).toBe('Song');
  });

  it('keeps the title and collapses whitespace around a marker', () => {
    expect(cleanMetadataForLookup('Song   -   Live')).toBe('Song');
    expect(cleanMetadataForLookup('Song\t(Official Audio)')).toBe('Song');
    expect(cleanMetadataForLookup('   Song   ')).toBe('Song');
  });
});

describe('cleanArtistForLookup', () => {
  it('drops the topic and vevo channel suffixes', () => {
    expect(cleanArtistForLookup('Artist - Topic')).toBe('Artist');
    expect(cleanArtistForLookup('Artist-Topic')).toBe('Artist');
    expect(cleanArtistForLookup('Artist VEVO')).toBe('Artist');
    expect(cleanArtistForLookup('ArtistVEVO')).toBe('Artist');
  });
});

describe('buildLyricsTarget', () => {
  it('splits an artist and title on the first dash', () => {
    expect(buildLyricsTarget(createTrack('Artist - Song'))).toMatchObject({
      artist: 'Artist',
      title: 'Song',
      fullTitle: 'Artist - Song',
    });
  });

  it('falls back to the channel artist when the title has no dash', () => {
    expect(buildLyricsTarget(createTrack('Just A Song'))).toMatchObject({
      artist: 'Test Artist',
      title: 'Just A Song',
    });
  });
});

describe('matching edge cases', () => {
  const target = {
    title: 'Song',
    fullTitle: 'Song',
    artistHint: 'A Perfect Circle',
    durationSec: 200,
  };

  it('does not match an artist on a filler word alone', () => {
    expect(artistMatches('A Somebody', target)).toBe(false);
    expect(artistMatches('Perfect Circle', target)).toBe(true);
  });

  it('keeps synced lyrics inside 15s and drops them beyond it', () => {
    expect(
      pickBestMatch(
        [
          {
            title: 'Song',
            artist: 'A Perfect Circle',
            durationSec: 215,
            hasSynced: true,
            value: 'fits',
          },
        ],
        target,
      )?.syncFits,
    ).toBe(true);

    const beyond = pickBestMatch(
      [
        {
          title: 'Song',
          artist: 'A Perfect Circle',
          durationSec: 216,
          hasSynced: true,
          value: 'plain only',
        },
      ],
      target,
    );
    expect(beyond?.syncFits).toBe(false);
  });

  it('rejects a different artist with a different duration', () => {
    expect(
      pickBestMatch(
        [
          {
            title: 'Song',
            artist: 'Someone Else',
            durationSec: 230,
            hasSynced: true,
            value: 'wrong',
          },
        ],
        target,
      ),
    ).toBeNull();
  });

  it('matches accented and decorated titles, rejects unrelated ones', () => {
    expect(
      titleMatches('Beyoncé (Live)', {
        title: 'Beyonce',
        fullTitle: 'Beyonce',
      }),
    ).toBe(true);
    expect(titleMatches('Completely Different', target)).toBe(false);
  });

  it('cleans parenthetical suffixes for ovh lookups', () => {
    expect(cleanTitleForOvh('Song (Live at Wembley)')).toBe('Song');
    expect(cleanTitleForOvh('Song (2019 Remaster) (Remix)')).toBe('Song');
    expect(cleanTitleForOvh('Song')).toBe('Song');
  });
});
