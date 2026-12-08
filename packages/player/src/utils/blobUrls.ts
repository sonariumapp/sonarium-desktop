import type { QueueItem, Track } from '@nuclearplayer/model';

const collectTrackBlobUrls = (track: Track): Set<string> => {
  const urls = new Set<string>();

  const add = (value: string | undefined) => {
    if (typeof value === 'string' && value.startsWith('blob:')) {
      urls.add(value);
    }
  };

  add(track.source?.id);

  for (const candidate of track.streamCandidates ?? []) {
    add(candidate.id);
    add(candidate.source?.id);
    add(candidate.stream?.url);
    add(candidate.stream?.source?.id);
  }

  for (const item of track.artwork?.items ?? []) {
    add(item.url);
  }
  for (const item of track.album?.artwork?.items ?? []) {
    add(item.url);
  }

  return urls;
};

export const isBlobBackedLocalTrack = (track: Track): boolean => {
  if (track.source?.provider === 'local') {
    return true;
  }

  return (track.streamCandidates ?? []).some(
    (candidate) =>
      candidate.source?.provider === 'local' ||
      (typeof candidate.stream?.url === 'string' &&
        candidate.stream.url.startsWith('blob:')) ||
      (typeof candidate.id === 'string' && candidate.id.startsWith('blob:')),
  );
};

export const revokeTrackBlobUrls = (track: Track): void => {
  for (const url of collectTrackBlobUrls(track)) {
    try {
      URL.revokeObjectURL(url);
    } catch {
      // Ignore invalid or already-revoked URLs
    }
  }
};

export const revokeQueueItemBlobUrls = (items: QueueItem[]): void => {
  const revoked = new Set<string>();
  for (const item of items) {
    for (const url of collectTrackBlobUrls(item.track)) {
      if (revoked.has(url)) {
        continue;
      }
      revoked.add(url);
      try {
        URL.revokeObjectURL(url);
      } catch {
        // Ignore invalid or already-revoked URLs
      }
    }
  }
};

export const revokeRemovedQueueItemBlobUrls = (
  removed: QueueItem[],
  remaining: QueueItem[],
): void => {
  // Blob URLs can be shared between queue items (same track added twice);
  // only revoke the ones that actually leave the queue.
  const retainedUrls = new Set<string>();
  for (const item of remaining) {
    for (const url of collectTrackBlobUrls(item.track)) {
      retainedUrls.add(url);
    }
  }

  const revoked = new Set<string>();
  for (const item of removed) {
    for (const url of collectTrackBlobUrls(item.track)) {
      if (retainedUrls.has(url) || revoked.has(url)) {
        continue;
      }
      revoked.add(url);
      try {
        URL.revokeObjectURL(url);
      } catch {
        // Ignore invalid or already-revoked URLs
      }
    }
  }
};
