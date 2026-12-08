import { BaseDirectory, remove } from '@tauri-apps/plugin-fs';

import type { QueueItem, Track } from '@nuclearplayer/model';

const LOCAL_SERVER_FILE =
  /^https?:\/\/(?:127\.0\.0\.1|localhost):\d+\/local\/([^/?#]+)/;

export const localFileNameFromUrl = (
  url: string | undefined,
): string | null => {
  if (!url) {
    return null;
  }
  const match = LOCAL_SERVER_FILE.exec(url);
  if (!match) {
    return null;
  }
  try {
    const name = decodeURIComponent(match[1]);
    return name.includes('/') || name.includes('\\') ? null : name;
  } catch {
    return null;
  }
};

export const collectLocalFileUrls = (track: Track): string[] => {
  const urls = new Set<string>();
  const add = (value: string | undefined) => {
    if (value) {
      urls.add(value);
    }
  };
  add(track.localFile?.fileUri);
  for (const candidate of track.streamCandidates ?? []) {
    add(candidate.stream?.url);
  }
  for (const item of track.artwork?.items ?? []) {
    add(item.url);
  }
  for (const item of track.album?.artwork?.items ?? []) {
    add(item.url);
  }
  return [...urls];
};

const collectQueueItemUrls = (item: QueueItem): string[] =>
  collectLocalFileUrls(item.track);

export const deleteOrphanedLocalFiles = async (
  removed: QueueItem[],
  remaining: QueueItem[],
): Promise<void> => {
  const retainedUrls = new Set<string>();
  for (const item of remaining) {
    for (const url of collectQueueItemUrls(item)) {
      const name = localFileNameFromUrl(url);
      if (name) {
        retainedUrls.add(name);
      }
    }
  }

  const toDelete = new Set<string>();
  for (const item of removed) {
    for (const url of collectQueueItemUrls(item)) {
      const name = localFileNameFromUrl(url);
      if (name && !retainedUrls.has(name)) {
        toDelete.add(name);
      }
    }
  }

  await Promise.all(
    [...toDelete].map(async (name) => {
      try {
        await remove(`downloads/${name}`, { baseDir: BaseDirectory.AppData });
      } catch {
        // File already gone or storage unavailable.
      }
    }),
  );
};
