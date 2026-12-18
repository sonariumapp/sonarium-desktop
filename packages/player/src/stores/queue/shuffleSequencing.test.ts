import { describe, expect, it } from 'vitest';

import type { QueueItem, Track } from '@nuclearplayer/model';

import {
  albumKey,
  primaryArtistKey,
  sequenceShuffle,
  trackIdentityKey,
} from './shuffleSequencing';

const makeTrack = (
  title: string,
  artist: string,
  albumTitle?: string,
): Track => ({
  title,
  artists: [{ name: artist, roles: ['primary'] }],
  album: albumTitle
    ? {
        title: albumTitle,
        source: { provider: 'test', id: `album:${albumTitle}` },
      }
    : undefined,
  source: { provider: 'test', id: `track:${title}` },
});

const makeItem = (
  id: string,
  title: string,
  artist: string,
  albumTitle?: string,
  origin?: QueueItem['origin'],
): QueueItem => ({
  id,
  track: makeTrack(title, artist, albumTitle),
  status: 'idle',
  addedAtIso: '2026-01-01T00:00:00.000Z',
  ...(origin ? { origin } : {}),
});

describe('shuffleSequencing', () => {
  it('normalizes artist, album and track identity keys', () => {
    const track = makeTrack('  Song  ', '  The Artist ', '  Album  ');
    expect(primaryArtistKey(track)).toBe('the artist');
    expect(albumKey(track)).toBe('album:the artist');
    expect(trackIdentityKey(track)).toBe('song:the artist');
  });

  it('avoids same-artist adjacency by pulling the next compatible track forward', () => {
    const items = [
      makeItem('a', 'A', 'X'),
      makeItem('b', 'B', 'X'),
      makeItem('c', 'C', 'Y'),
      makeItem('d', 'D', 'Y'),
    ];

    const result = sequenceShuffle(['a', 'b', 'c', 'd'], items);

    expect(result).toEqual(['a', 'c', 'b', 'd']);
    expect(new Set(result)).toEqual(new Set(['a', 'b', 'c', 'd']));
  });

  it('avoids same-album adjacency with normalized album titles', () => {
    const items = [
      makeItem('a', 'Intro', 'Artist', ' One '),
      makeItem('b', 'Second', 'Artist', 'one'),
      makeItem('c', 'Elsewhere', 'Other', 'Two'),
    ];

    const result = sequenceShuffle(['a', 'b', 'c'], items);

    expect(result).toEqual(['a', 'c', 'b']);
  });

  it('avoids an adjacency with the track that is currently playing', () => {
    const items = [
      makeItem('current', 'Current', 'X'),
      makeItem('same', 'Same Artist', 'X'),
      makeItem('other', 'Other Artist', 'Y'),
    ];

    const result = sequenceShuffle(['same', 'other'], items, {
      previousId: 'current',
    });

    expect(result).toEqual(['other', 'same']);
  });

  it('preserves the picked order when every remaining track conflicts', () => {
    const items = [
      makeItem('a', 'A', 'Same'),
      makeItem('b', 'B', 'Same'),
      makeItem('c', 'C', 'Same'),
    ];

    expect(sequenceShuffle(['a', 'b', 'c'], items)).toEqual(['a', 'b', 'c']);
  });

  it('moves recently played tracks behind fresh ones', () => {
    const items = [
      makeItem('a', 'A', 'Artist A'),
      makeItem('b', 'B', 'Artist B'),
      makeItem('c', 'C', 'Artist C'),
      makeItem('d', 'D', 'Artist D'),
    ];
    const recentKeys = new Set([
      trackIdentityKey(items[0]!.track),
      trackIdentityKey(items[2]!.track),
    ]);

    const result = sequenceShuffle(['a', 'b', 'c', 'd'], items, {
      recentKeys,
    });

    expect(result).toEqual(['b', 'd', 'a', 'c']);
  });

  it('interleaves smart additions after every two user tracks', () => {
    const items = [
      makeItem('own-1', 'Own 1', 'O1'),
      makeItem('own-2', 'Own 2', 'O2'),
      makeItem('own-3', 'Own 3', 'O3'),
      makeItem('own-4', 'Own 4', 'O4'),
      makeItem('smart-1', 'Rec 1', 'R1', undefined, 'smart'),
      makeItem('smart-2', 'Rec 2', 'R2', undefined, 'smart'),
    ];

    const result = sequenceShuffle(
      ['own-1', 'own-2', 'own-3', 'own-4', 'smart-1', 'smart-2'],
      items,
      { interleaveSmart: true },
    );

    expect(result).toEqual([
      'own-1',
      'own-2',
      'smart-1',
      'own-3',
      'own-4',
      'smart-2',
    ]);
    const smartIds = new Set(['smart-1', 'smart-2']);
    for (let index = 1; index < result.length; index++) {
      expect(
        smartIds.has(result[index - 1]!) && smartIds.has(result[index]!),
      ).toBe(false);
    }
  });

  it('spreads leftover smart tracks across remaining user gaps', () => {
    const items = [
      makeItem('own-1', 'Own 1', 'O1'),
      makeItem('own-2', 'Own 2', 'O2'),
      makeItem('smart-1', 'Rec 1', 'R1', undefined, 'smart'),
      makeItem('smart-2', 'Rec 2', 'R2', undefined, 'smart'),
    ];

    const result = sequenceShuffle(
      ['own-1', 'own-2', 'smart-1', 'smart-2'],
      items,
      { interleaveSmart: true },
    );

    expect(result).toEqual(['own-1', 'smart-1', 'own-2', 'smart-2']);
  });

  it('is deterministic and returns a permutation of the input', () => {
    const items = [
      makeItem('a', 'A', 'X'),
      makeItem('b', 'B', 'Y'),
      makeItem('c', 'C', 'X'),
      makeItem('d', 'D', 'Z'),
    ];
    const input = ['a', 'b', 'c', 'd'];

    const first = sequenceShuffle(input, items);
    const second = sequenceShuffle(input, items);

    expect(first).toEqual(second);
    expect([...first].sort()).toEqual([...input].sort());
  });
});
