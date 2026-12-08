import { describe, expect, it } from 'vitest';

import { createTrack } from '../../test/fixtures/queue';
import {
  buildLyricsTarget,
  cleanArtistForLookup,
  cleanMetadataForLookup,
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
