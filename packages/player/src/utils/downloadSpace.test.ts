import { describe, expect, it } from 'vitest';

import type { StreamCandidate } from '@nuclearplayer/model';

import {
  DEFAULT_DOWNLOAD_BITRATE_KBPS,
  DOWNLOAD_SPACE_MARGIN_BYTES,
  estimateBatchRequiredBytes,
  estimateDownloadBytes,
  estimateRequiredDownloadBytes,
  formatStorageSize,
  notEnoughSpaceMessage,
  UNKNOWN_DOWNLOAD_ESTIMATE_BYTES,
} from './downloadSpace';

const candidate = (overrides: Partial<StreamCandidate> = {}) =>
  ({
    id: 'c1',
    title: 'Song',
    failed: false,
    source: { provider: 'test', id: 'c1' },
    stream: {
      url: 'https://example.com/song.m4a',
      protocol: 'https',
      source: { provider: 'test', id: 'c1' },
    },
    ...overrides,
  }) as StreamCandidate;

describe('downloadSpace', () => {
  it('uses the provider content length when present', () => {
    const item = candidate();
    item.stream!.contentLengthBytes = 5_000_000;
    expect(estimateDownloadBytes([item], 300_000)).toBe(5_000_000);
  });

  it('estimates from duration and bitrate when length is unknown', () => {
    const item = candidate();
    item.stream!.durationMs = 120_000;
    item.stream!.bitrateKbps = 320;
    // 120s at 320 kbps = 4.8 MB
    expect(estimateDownloadBytes([item])).toBe(4_800_000);
  });

  it('falls back to the default bitrate for a known duration', () => {
    const bytes = estimateDownloadBytes([], 60_000);
    expect(bytes).toBe(
      (60_000 / 1000) * DEFAULT_DOWNLOAD_BITRATE_KBPS * (1000 / 8),
    );
  });

  it('adds a safety margin and unknown-size floor to required space', () => {
    const required = estimateRequiredDownloadBytes([], undefined);
    expect(required).toBe(
      UNKNOWN_DOWNLOAD_ESTIMATE_BYTES + DOWNLOAD_SPACE_MARGIN_BYTES,
    );
  });

  it('uses the smallest candidate estimate and one margin for batches', () => {
    const small = candidate({ durationMs: 60_000 });
    small.stream!.durationMs = 60_000;
    small.stream!.bitrateKbps = 128;
    const large = candidate({ durationMs: 60_000 });
    large.stream!.durationMs = 60_000;
    large.stream!.bitrateKbps = 320;

    expect(estimateDownloadBytes([large, small])).toBe(960_000);

    const required = estimateBatchRequiredBytes([
      { durationMs: 60_000, streamCandidates: [small] },
      { durationMs: 60_000, streamCandidates: [small] },
    ]);
    expect(required).toBe(960_000 * 2 + DOWNLOAD_SPACE_MARGIN_BYTES);
  });

  it('formats storage sizes and explains how to recover from low space', () => {
    expect(formatStorageSize(0)).toBe('0 MB');
    expect(formatStorageSize(5 * 1024 * 1024)).toBe('5.0 MB');
    expect(formatStorageSize(30 * 1024 * 1024)).toBe('30 MB');
    expect(formatStorageSize(2 * 1024 * 1024 * 1024)).toBe('2.0 GB');

    const message = notEnoughSpaceMessage(
      30 * 1024 * 1024,
      4 * 1024 * 1024,
      'Song',
    );
    expect(message).toContain('Not enough space for "Song"');
    expect(message).toContain('30 MB');
    expect(message).toContain('4.0 MB');
    expect(message).toContain('Free up space or remove some downloads');
  });
});
