import type { StreamCandidate } from '@nuclearplayer/model';

export const DOWNLOAD_SPACE_MARGIN_BYTES = 16 * 1024 * 1024;
export const UNKNOWN_DOWNLOAD_ESTIMATE_BYTES = 8 * 1024 * 1024;
export const DEFAULT_DOWNLOAD_BITRATE_KBPS = 192;

type SpaceCandidate = Pick<StreamCandidate, 'stream' | 'durationMs'>;

export const estimateCandidateBytes = (
  candidate: SpaceCandidate | undefined,
  fallbackDurationMs?: number,
): number => {
  const stream = candidate?.stream;
  const contentLength = stream?.contentLengthBytes;
  if (
    typeof contentLength === 'number' &&
    Number.isFinite(contentLength) &&
    contentLength > 0
  ) {
    return Math.ceil(contentLength);
  }

  const durationMs =
    stream?.durationMs ?? candidate?.durationMs ?? fallbackDurationMs;
  if (
    typeof durationMs === 'number' &&
    Number.isFinite(durationMs) &&
    durationMs > 0
  ) {
    const bitrateKbps =
      stream?.bitrateKbps &&
      Number.isFinite(stream.bitrateKbps) &&
      stream.bitrateKbps > 0
        ? stream.bitrateKbps
        : DEFAULT_DOWNLOAD_BITRATE_KBPS;
    return Math.ceil((durationMs / 1000) * bitrateKbps * (1000 / 8));
  }

  return 0;
};

export const estimateDownloadBytes = (
  candidates: SpaceCandidate[] | undefined,
  fallbackDurationMs?: number,
): number => {
  const estimates = (candidates ?? [])
    .map((candidate) => estimateCandidateBytes(candidate, fallbackDurationMs))
    .filter((bytes) => bytes > 0);
  if (estimates.length > 0) {
    return Math.min(...estimates);
  }
  return estimateCandidateBytes(undefined, fallbackDurationMs);
};

export const estimateRequiredDownloadBytes = (
  candidates: SpaceCandidate[] | undefined,
  fallbackDurationMs?: number,
): number => {
  const estimate = estimateDownloadBytes(candidates, fallbackDurationMs);
  return (
    (estimate > 0 ? estimate : UNKNOWN_DOWNLOAD_ESTIMATE_BYTES) +
    DOWNLOAD_SPACE_MARGIN_BYTES
  );
};

export const estimateBatchRequiredBytes = (
  tracks: Array<{
    streamCandidates?: SpaceCandidate[];
    durationMs?: number;
  }>,
): number => {
  const total = tracks.reduce((sum, track) => {
    const estimate = estimateDownloadBytes(
      track.streamCandidates,
      track.durationMs,
    );
    return sum + (estimate > 0 ? estimate : UNKNOWN_DOWNLOAD_ESTIMATE_BYTES);
  }, 0);
  return total + DOWNLOAD_SPACE_MARGIN_BYTES;
};

export const formatStorageSize = (bytes: number): string => {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 MB';
  }
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(1)} GB`;
  }
  if (mb >= 10) {
    return `${Math.round(mb)} MB`;
  }
  return `${mb.toFixed(1)} MB`;
};

export const notEnoughSpaceMessage = (
  requiredBytes: number,
  availableBytes: number,
  trackTitle?: string,
): string => {
  const subject = trackTitle ? ` for "${trackTitle}"` : '';
  return `Not enough space${subject}: about ${formatStorageSize(requiredBytes)} is needed, but only ${formatStorageSize(availableBytes)} is free. Free up space or remove some downloads, then try again.`;
};
