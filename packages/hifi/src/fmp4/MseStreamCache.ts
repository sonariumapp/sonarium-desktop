const CACHE_TTL_MS = 5 * 60 * 1000;
const MAX_HEADER_ENTRIES = 6;
const MAX_SEGMENT_TOTAL_BYTES = 16 * 1024 * 1024;

type HeaderEntry = {
  bytes: Uint8Array;
  expiresAt: number;
};

type SegmentEntry = {
  url: string;
  bytes: Uint8Array;
  expiresAt: number;
};

/**
 * Bounded LRU + TTL cache for parsed fMP4 init/sidx headers and media segments.
 * Enables instant MSE session remounts (e.g. Linux WebKitGTK seek remounts)
 * without repeating header or already-buffered segment range fetches.
 */
export class MseStreamCache {
  private readonly headers = new Map<string, HeaderEntry>();
  private readonly segments = new Map<string, SegmentEntry>();
  private totalSegmentBytes = 0;

  constructor(
    private readonly ttlMs = CACHE_TTL_MS,
    private readonly maxHeaders = MAX_HEADER_ENTRIES,
    private readonly maxSegmentBytes = MAX_SEGMENT_TOTAL_BYTES,
    private readonly now: () => number = () => Date.now(),
  ) {}

  getHeader(url: string): Uint8Array | null {
    const entry = this.headers.get(url);
    if (!entry) {
      return null;
    }
    if (entry.expiresAt <= this.now()) {
      this.headers.delete(url);
      return null;
    }
    // Refresh LRU recency
    this.headers.delete(url);
    this.headers.set(url, entry);
    return entry.bytes.slice();
  }

  setHeader(url: string, bytes: Uint8Array): void {
    const existing = this.headers.get(url);
    if (existing) {
      this.headers.delete(url);
    }
    while (this.headers.size >= this.maxHeaders) {
      const oldestKey = this.headers.keys().next().value;
      if (oldestKey === undefined) {
        break;
      }
      this.headers.delete(oldestKey);
    }
    this.headers.set(url, {
      bytes: bytes.slice(),
      expiresAt: this.now() + this.ttlMs,
    });
  }

  getSegment(
    url: string,
    startByte: number,
    endByte: number,
  ): Uint8Array | null {
    const key = segmentKey(url, startByte, endByte);
    const entry = this.segments.get(key);
    if (!entry) {
      return null;
    }
    if (entry.expiresAt <= this.now()) {
      this.deleteSegmentEntry(key, entry);
      return null;
    }
    // Refresh LRU recency
    this.segments.delete(key);
    this.segments.set(key, entry);
    return entry.bytes.slice();
  }

  setSegment(
    url: string,
    startByte: number,
    endByte: number,
    bytes: Uint8Array,
  ): void {
    if (bytes.byteLength > this.maxSegmentBytes) {
      return;
    }
    const key = segmentKey(url, startByte, endByte);
    const existing = this.segments.get(key);
    if (existing) {
      this.deleteSegmentEntry(key, existing);
    }

    const now = this.now();
    for (const [k, entry] of this.segments.entries()) {
      if (entry.expiresAt <= now) {
        this.deleteSegmentEntry(k, entry);
      }
    }

    while (
      this.totalSegmentBytes + bytes.byteLength > this.maxSegmentBytes &&
      this.segments.size > 0
    ) {
      const oldest = this.segments.entries().next().value;
      if (!oldest) {
        break;
      }
      this.deleteSegmentEntry(oldest[0], oldest[1]);
    }

    this.segments.set(key, {
      url,
      bytes: bytes.slice(),
      expiresAt: now + this.ttlMs,
    });
    this.totalSegmentBytes += bytes.byteLength;
  }

  invalidateUrl(url: string): void {
    this.headers.delete(url);
    for (const [key, entry] of [...this.segments.entries()]) {
      if (entry.url === url) {
        this.deleteSegmentEntry(key, entry);
      }
    }
  }

  clear(): void {
    this.headers.clear();
    this.segments.clear();
    this.totalSegmentBytes = 0;
  }

  private deleteSegmentEntry(key: string, entry: SegmentEntry): void {
    this.segments.delete(key);
    this.totalSegmentBytes = Math.max(
      0,
      this.totalSegmentBytes - entry.bytes.byteLength,
    );
  }
}

const segmentKey = (url: string, startByte: number, endByte: number): string =>
  `${url}:${startByte}-${endByte}`;

export const defaultMseStreamCache = new MseStreamCache();

export const clearMseStreamCache = (): void => {
  defaultMseStreamCache.clear();
};
