import { ArtworkSet, artworkVariantUrl, pickArtwork } from '.';

describe('Artwork helpers', () => {
  it('should pick nothing when the set is empty', () => {
    const set: ArtworkSet = {
      items: [],
    };

    const artwork = pickArtwork(set, 'avatar', 100);
    expect(artwork).toBeUndefined();
  });

  it('should prefer items with matching purpose', () => {
    const set: ArtworkSet = {
      items: [
        { url: 'a', width: 256, height: 256, purpose: 'cover' },
        { url: 'b', width: 256, height: 256, purpose: 'avatar' },
        { url: 'c', width: 256, height: 256, purpose: 'thumbnail' },
      ],
    };

    const artwork = pickArtwork(set, 'avatar', 256);
    expect(artwork?.url).toBe('b');
  });

  it('should pick the size closest to target for square purposes', () => {
    const set: ArtworkSet = {
      items: [
        { url: 's-100', width: 100, height: 100, purpose: 'avatar' },
        { url: 's-200', width: 200, height: 200, purpose: 'avatar' },
        { url: 's-300', width: 300, height: 300, purpose: 'avatar' },
      ],
    };

    const artwork = pickArtwork(set, 'avatar', 220);
    expect(artwork?.url).toBe('s-200');
  });

  it('should favor 16:9 for background purpose over square', () => {
    const set: ArtworkSet = {
      items: [
        { url: 'square', width: 256, height: 256, purpose: 'background' },
        { url: 'widescreen', width: 320, height: 180, purpose: 'background' },
      ],
    };

    const artwork = pickArtwork(set, 'background', 256);
    expect(artwork?.url).toBe('widescreen');
  });

  it('should fall back to the first item when no candidates match', () => {
    const set: ArtworkSet = {
      items: [
        { url: 'first', width: 256, height: 256, purpose: 'cover' },
        { url: 'second', width: 256, height: 256, purpose: 'cover' },
      ],
    };

    const artwork = pickArtwork(set, 'background', 256);
    expect(artwork?.url).toBe('first');
  });

  it('should ignore items without a usable url when selecting candidates', () => {
    const set: ArtworkSet = {
      items: [
        { url: '', width: 195, height: 195, purpose: 'avatar' },
        { url: 'valid', width: 200, height: 200, purpose: 'avatar' },
      ],
    };

    const artwork = pickArtwork(set, 'avatar', 190);
    expect(artwork?.url).toBe('valid');
  });

  it('should consider items without purpose as candidates and pick by aspect/size', () => {
    const set: ArtworkSet = {
      items: [
        { url: 'no-purpose-square-220', width: 220, height: 220 },
        { url: 'no-purpose-rect', width: 320, height: 180 },
      ],
    };

    const artwork = pickArtwork(set, 'avatar', 200);
    expect(artwork?.url).toBe('no-purpose-square-220');
  });

  it('considers images without height or width as having the aspect ratio of 1', () => {
    const set: ArtworkSet = {
      items: [
        { url: 'no-dimensions' },
        { url: 'valid', width: 200, height: 100 },
      ],
    };

    const artwork = pickArtwork(set, 'avatar', 200);
    expect(artwork?.url).toBe('no-dimensions');
  });

  it('rewrites known provider artwork URLs to a smaller variant', () => {
    expect(
      artworkVariantUrl(
        'https://is1-ssl.mzstatic.com/image/thumb/abc/1000x1000bb.jpg',
        300,
      ),
    ).toBe('https://is1-ssl.mzstatic.com/image/thumb/abc/300x300bb.jpg');
    expect(
      artworkVariantUrl(
        'https://e-cdns-images.dzcdn.net/images/cover/abc/1000x1000-000000-80-0-0.jpg',
        120,
      ),
    ).toBe(
      'https://e-cdns-images.dzcdn.net/images/cover/abc/120x120-000000-80-0-0.jpg',
    );
    expect(
      artworkVariantUrl('https://i1.sndcdn.com/artworks-abc-t500x500.jpg', 200),
    ).toBe('https://i1.sndcdn.com/artworks-abc-t300x300.jpg');
    expect(
      artworkVariantUrl(
        'https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg',
        300,
      ),
    ).toBe('https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg');
  });

  it('never upscales provider artwork variants or rewrites unknown hosts', () => {
    expect(
      artworkVariantUrl(
        'https://is1-ssl.mzstatic.com/image/thumb/abc/100x100bb.jpg',
        600,
      ),
    ).toBe('https://is1-ssl.mzstatic.com/image/thumb/abc/100x100bb.jpg');
    expect(
      artworkVariantUrl(
        'https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg',
        900,
      ),
    ).toBe('https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg');
    expect(artworkVariantUrl('https://cdn.example.com/cover.jpg', 64)).toBe(
      'https://cdn.example.com/cover.jpg',
    );
    expect(artworkVariantUrl('http://127.0.0.1:9100/local/cover.jpg', 64)).toBe(
      'http://127.0.0.1:9100/local/cover.jpg',
    );
  });

  it('applies the variant rewrite to the artwork picked for a target size', () => {
    const set: ArtworkSet = {
      items: [
        {
          url: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg',
          purpose: 'thumbnail',
        },
      ],
    };

    expect(pickArtwork(set, 'thumbnail', 64)?.url).toBe(
      'https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg',
    );
  });
});
