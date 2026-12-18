import type { Artwork, ArtworkPurpose, ArtworkSet } from './index';

const STANDARD_SIZES = [
  64, 100, 120, 200, 250, 300, 400, 500, 600, 800, 1000, 1200,
];
const DEEZER_SIZES = [56, 120, 250, 500, 1000, 2000];

const sizeAtLeast = (sizes: readonly number[], targetPx: number): number => {
  const target = Math.max(1, Math.ceil(targetPx));
  return sizes.find((size) => size >= target) ?? sizes[sizes.length - 1];
};

const parseHost = (url: string): URL | undefined => {
  try {
    return new URL(url);
  } catch {
    return undefined;
  }
};

const downscaleDimension = (
  width: number,
  height: number,
  targetPx: number,
  sizes: readonly number[],
): number | undefined => {
  const requested = sizeAtLeast(sizes, targetPx);
  if (Math.min(width, height) <= requested) {
    return undefined;
  }
  return requested;
};

const appleArtworkVariant = (
  url: URL,
  targetPx: number,
): string | undefined => {
  if (!/(^|\.)mzstatic\.com$/i.test(url.hostname)) {
    return undefined;
  }
  const match = /\/(\d+)x(\d+)(bb(?:-\d+)?\.[a-z0-9]+)$/i.exec(url.pathname);
  if (!match) {
    return undefined;
  }
  const size = downscaleDimension(
    Number(match[1]),
    Number(match[2]),
    targetPx,
    STANDARD_SIZES,
  );
  if (!size) {
    return undefined;
  }
  url.pathname = url.pathname.replace(match[0], `/${size}x${size}${match[3]}`);
  return url.toString();
};

const deezerArtworkVariant = (
  url: URL,
  targetPx: number,
): string | undefined => {
  if (!/(^|\.)dzcdn\.net$/i.test(url.hostname)) {
    return undefined;
  }
  const match = /\/(\d+)x(\d+)(-\d+-\d+-\d+-\d+)(\.[a-z0-9]+)$/i.exec(
    url.pathname,
  );
  if (!match) {
    return undefined;
  }
  const size = downscaleDimension(
    Number(match[1]),
    Number(match[2]),
    targetPx,
    DEEZER_SIZES,
  );
  if (!size) {
    return undefined;
  }
  url.pathname = url.pathname.replace(
    match[0],
    `/${size}x${size}${match[3]}${match[4]}`,
  );
  return url.toString();
};

const soundcloudArtworkVariant = (
  url: URL,
  targetPx: number,
): string | undefined => {
  if (!/(^|\.)sndcdn\.com$/i.test(url.hostname)) {
    return undefined;
  }
  const match =
    /-(t\d+x\d+|large|crop|original|badge|small|tiny|mini)(\.[a-z0-9]+)$/i.exec(
      url.pathname,
    );
  if (!match) {
    return undefined;
  }
  const current = match[1].toLowerCase();
  const currentSize =
    current === 't500x500'
      ? 500
      : current === 't300x300'
        ? 300
        : current === 'large'
          ? 100
          : current === 'small' || current === 'tiny' || current === 'mini'
            ? 32
            : current === 'badge'
              ? 20
              : Number.POSITIVE_INFINITY;
  const requested =
    targetPx <= 100 ? 'large' : targetPx <= 300 ? 't300x300' : 't500x500';
  const requestedSize =
    requested === 'large' ? 100 : requested === 't300x300' ? 300 : 500;
  if (currentSize <= requestedSize) {
    return undefined;
  }
  url.pathname = url.pathname.replace(match[0], `-${requested}${match[2]}`);
  return url.toString();
};

const YOUTUBE_VARIANTS: Array<{ name: string; width: number }> = [
  { name: 'default', width: 120 },
  { name: 'mqdefault', width: 320 },
  { name: 'hqdefault', width: 480 },
  { name: 'sddefault', width: 640 },
  { name: 'maxresdefault', width: 1280 },
];

const youtubeArtworkVariant = (
  url: URL,
  targetPx: number,
): string | undefined => {
  if (!/(^|\.)(ytimg\.com|youtube\.com)$/i.test(url.hostname)) {
    return undefined;
  }
  const match = /^\/(vi(?:_webp)?\/[^/]+)\/([a-z0-9]+)(\.[a-z0-9]+)$/i.exec(
    url.pathname,
  );
  if (!match) {
    return undefined;
  }
  const current = YOUTUBE_VARIANTS.find(
    (variant) => variant.name === match[2].toLowerCase(),
  );
  if (!current) {
    return undefined;
  }
  const requested =
    YOUTUBE_VARIANTS.find((variant) => variant.width >= targetPx) ??
    YOUTUBE_VARIANTS[YOUTUBE_VARIANTS.length - 1];
  if (requested.width >= current.width) {
    return undefined;
  }
  url.pathname = `/${match[1]}/${requested.name}${match[3]}`;
  return url.toString();
};

/**
 * Rewrite known provider artwork URLs to a variant close to the requested
 * render size. Unknown providers and local URLs are returned unchanged.
 */
export const artworkVariantUrl = (url: string, targetPx: number): string => {
  if (!url || !Number.isFinite(targetPx) || targetPx <= 0) {
    return url;
  }
  const parsed = parseHost(url);
  if (
    !parsed ||
    (parsed.protocol !== 'https:' && parsed.protocol !== 'http:')
  ) {
    return url;
  }
  try {
    return (
      appleArtworkVariant(parsed, targetPx) ??
      deezerArtworkVariant(new URL(url), targetPx) ??
      soundcloudArtworkVariant(new URL(url), targetPx) ??
      youtubeArtworkVariant(new URL(url), targetPx) ??
      url
    );
  } catch {
    return url;
  }
};

export function pickArtwork(
  set: ArtworkSet | undefined,
  purpose: ArtworkPurpose,
  targetPx: number,
): Artwork | undefined {
  if (!set?.items?.length) {
    return undefined;
  }

  const candidates = set.items.filter((item) => {
    if (item.purpose && item.purpose !== purpose) {
      return false;
    }
    if (!item.url) {
      return false;
    }
    return true;
  });

  if (!candidates.length) {
    return set.items[0];
  }

  const getAspectRatio = (artwork: Artwork): number => {
    if (!artwork.width || !artwork.height) {
      return 1;
    }
    return artwork.width / artwork.height;
  };

  const getTargetAspectRatio = (p: ArtworkPurpose): number => {
    switch (p) {
      case 'avatar':
      case 'thumbnail':
        return 1;
      case 'cover':
        return 1;
      case 'background':
        return 16 / 9;
      default:
        return 1;
    }
  };

  const targetAspect = getTargetAspectRatio(purpose);

  const picked = candidates
    .map((artwork) => {
      const size = Math.min(artwork.width || 0, artwork.height || 0);
      const aspectDiff = Math.abs(getAspectRatio(artwork) - targetAspect);
      const sizeDiff = Math.abs(size - targetPx);
      const upscaleFactor = size < targetPx ? targetPx / size : 1;

      return {
        artwork,
        score:
          (upscaleFactor > 1.5 ? -1000 : 0) +
          -aspectDiff * 50 +
          -sizeDiff * 0.1,
      };
    })
    .sort((a, b) => b.score - a.score)[0]?.artwork;
  if (!picked) {
    return undefined;
  }
  const variantUrl = artworkVariantUrl(picked.url, targetPx);
  return variantUrl === picked.url ? picked : { ...picked, url: variantUrl };
}
