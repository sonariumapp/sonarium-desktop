import { PlaylistBuilder } from '../../test/builders/PlaylistBuilder';
import { buildThumbnails } from './buildThumbnails';

describe('buildThumbnails', () => {
  it('uses the custom playlist artwork first', () => {
    const playlist = new PlaylistBuilder()
      .withArtwork('https://example.com/custom.jpg')
      .withTrackArtworks([
        'https://example.com/track-one.jpg',
        'https://example.com/track-two.jpg',
      ])
      .build();

    expect(buildThumbnails(playlist)).toEqual([
      'https://example.com/custom.jpg',
    ]);
  });

  it('builds a mosaic from four unique track covers', () => {
    const playlist = new PlaylistBuilder()
      .withTrackArtworks([
        'https://example.com/one.jpg',
        'https://example.com/two.jpg',
        'https://example.com/three.jpg',
        'https://example.com/four.jpg',
        'https://example.com/one.jpg',
      ])
      .build();

    expect(buildThumbnails(playlist)).toEqual([
      'https://example.com/one.jpg',
      'https://example.com/two.jpg',
      'https://example.com/three.jpg',
      'https://example.com/four.jpg',
    ]);
  });

  it('shows a single cover when there are fewer than four unique covers', () => {
    const playlist = new PlaylistBuilder()
      .withTrackArtworks([
        'https://example.com/one.jpg',
        'https://example.com/two.jpg',
        'https://example.com/three.jpg',
      ])
      .build();

    expect(buildThumbnails(playlist)).toEqual(['https://example.com/one.jpg']);
  });
});
