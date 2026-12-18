import type { QueueItem, Track } from '@nuclearplayer/model';

export type ShuffleSequencingOptions = {
  /** Item that plays before the first returned item, used for adjacency. */
  previousId?: string | null;
  /** Track keys played during the current history window. */
  recentKeys?: ReadonlySet<string>;
  /** Interleave Smart Shuffle additions after every two user tracks. */
  interleaveSmart?: boolean;
};

export const normalizeTrackKey = (title: string, artists: string[]): string =>
  `${title.trim().toLowerCase()}:${artists
    .map((artist) => artist.trim().toLowerCase())
    .join(',')}`;

export const trackIdentityKey = (track: Track): string =>
  normalizeTrackKey(
    track.title,
    track.artists?.map((artist) => artist.name) ?? [],
  );

export const primaryArtistKey = (track: Track): string =>
  (track.artists?.[0]?.name ?? '').trim().toLowerCase();

export const albumKey = (track: Track): string => {
  const title = (track.album?.title ?? '').trim().toLowerCase();
  if (!title) {
    return '';
  }
  const artist = (
    track.album?.artists?.[0]?.name ??
    track.artists?.[0]?.name ??
    ''
  )
    .trim()
    .toLowerCase();
  return `${title}:${artist}`;
};

/**
 * Places Smart Shuffle recommendations after every two user tracks when
 * possible. Leftover recommendations (only reachable after the user removes
 * user tracks) fill the remaining gaps before any adjacency is unavoidable.
 */
const interleaveSmartIds = (
  orderedIds: string[],
  byId: Map<string, QueueItem>,
): string[] => {
  const isSmart = (id: string) => byId.get(id)?.origin === 'smart';
  const own = orderedIds.filter((id) => !isSmart(id));
  const smart = orderedIds.filter((id) => isSmart(id));
  if (own.length === 0 || smart.length === 0) {
    return orderedIds;
  }

  const slots: number[] = [];
  for (
    let index = 1;
    index < own.length && slots.length < smart.length;
    index += 2
  ) {
    slots.push(index);
  }
  for (
    let index = 0;
    index < own.length && slots.length < smart.length;
    index += 2
  ) {
    slots.push(index);
  }
  slots.sort((a, b) => a - b);

  const smartAfterSlot = new Map<number, string>();
  slots.forEach((slot, index) => {
    smartAfterSlot.set(slot, smart[index]!);
  });

  const mixed: string[] = [];
  for (let index = 0; index < own.length; index++) {
    mixed.push(own[index]!);
    const smartId = smartAfterSlot.get(index);
    if (smartId) {
      mixed.push(smartId);
    }
  }
  for (let index = slots.length; index < smart.length; index++) {
    mixed.push(smart[index]!);
  }
  return mixed;
};

/**
 * Turns a weighted/uniform pick into a playable shuffle order: recently played
 * tracks move to the back, Smart Shuffle additions follow every two user
 * tracks, and same-artist/album neighbours are avoided when another item can
 * take the slot. The input order is kept wherever the constraints allow, so
 * the result is deterministic given the same pick and metadata.
 */
export const sequenceShuffle = (
  pickedIds: string[],
  items: QueueItem[],
  options: ShuffleSequencingOptions = {},
): string[] => {
  const byId = new Map(items.map((item) => [item.id, item]));
  let orderedIds = pickedIds;

  if (options.recentKeys && options.recentKeys.size > 0) {
    const fresh: string[] = [];
    const recent: string[] = [];
    for (const id of pickedIds) {
      const track = byId.get(id)?.track;
      if (track && options.recentKeys.has(trackIdentityKey(track))) {
        recent.push(id);
      } else {
        fresh.push(id);
      }
    }
    orderedIds = [...fresh, ...recent];
  }

  if (options.interleaveSmart) {
    orderedIds = interleaveSmartIds(orderedIds, byId);
  }

  const remaining = [...orderedIds];
  const result: string[] = [];
  let previousId = options.previousId ?? null;

  while (remaining.length > 0) {
    const previousItem = previousId ? byId.get(previousId) : undefined;
    const previousArtist = previousItem
      ? primaryArtistKey(previousItem.track)
      : '';
    const previousAlbum = previousItem ? albumKey(previousItem.track) : '';
    const previousIsSmart = previousItem?.origin === 'smart';
    const hasOwnCandidate = remaining.some(
      (id) => byId.get(id)?.origin !== 'smart',
    );

    let nextIndex = remaining.findIndex((id) => {
      const item = byId.get(id);
      if (!item) {
        return true;
      }
      if (previousIsSmart && item.origin === 'smart' && hasOwnCandidate) {
        return false;
      }
      const artist = primaryArtistKey(item.track);
      if (previousArtist && artist && artist === previousArtist) {
        return false;
      }
      const album = albumKey(item.track);
      if (previousAlbum && album && album === previousAlbum) {
        return false;
      }
      return true;
    });
    if (nextIndex === -1) {
      nextIndex = 0;
    }
    const [nextId] = remaining.splice(nextIndex, 1);
    if (!nextId) {
      break;
    }
    result.push(nextId);
    previousId = nextId;
  }

  return result;
};
