import { LazyStore } from '@tauri-apps/plugin-store';
import { StateCreator } from 'zustand';

import type { QueueItem } from '@nuclearplayer/model';
import { stripResolutionState } from '@nuclearplayer/model';

import { Logger } from '../../services/logger';
import { playbackSettings } from '../../services/playbackSettings';
import { shufflePickForItems } from '../../services/shufflePlayCounts';
import { errorMessage } from '../../utils/errorMessage';
import { PlayOrder } from './playOrder';
import type { QueueStore } from './types';

const QUEUE_FILE = 'queue.json';
const store = new LazyStore(QUEUE_FILE);

const loadPlayOrder = async (
  state: Pick<QueueStore, 'items' | 'currentIndex'>,
) => {
  if (!playbackSettings.shuffleEnabled) {
    return { playOrder: [], playCursor: 0, playNextTailId: null };
  }

  const playOrder = (await store.get<string[]>('queue.playOrder')) ?? [];
  const itemIdSet = new Set(state.items.map((item) => item.id));
  const isValidPlayOrder =
    playOrder.length === state.items.length &&
    new Set(playOrder).size === playOrder.length &&
    playOrder.every((id) => itemIdSet.has(id));
  if (!isValidPlayOrder) {
    const currentItemId = state.items[state.currentIndex]?.id;
    const shuffled = PlayOrder.fromQueue(
      state.items,
      state.currentIndex,
    ).shuffle(shufflePickForItems(state.items, currentItemId));
    return {
      playOrder: shuffled.itemIds,
      playCursor: shuffled.cursor,
      playNextTailId: shuffled.playNextTailId,
    };
  }
  const rawCursor = (await store.get<number>('queue.playCursor')) ?? 0;
  const playCursor =
    rawCursor >= 0 && rawCursor < playOrder.length ? rawCursor : 0;
  const rawTail =
    (await store.get<string | null>('queue.playNextTailId')) ?? null;
  const playNextTailId =
    rawTail && playOrder.includes(rawTail) ? rawTail : null;
  return { playOrder, playCursor, playNextTailId };
};

// Blob URLs die with the WebView that created them. Keeping one in a queue
// loaded from disk would either fail silently or resolve the same title from a
// provider and play the wrong song.
const dropDeadBlobSources = (track: QueueItem['track']): QueueItem['track'] => {
  const next = { ...track };
  next.streamCandidates = (track.streamCandidates ?? []).filter(
    (candidate) => !candidate.stream?.url?.startsWith('blob:'),
  );
  if (!next.streamCandidates || next.streamCandidates.length === 0) {
    delete next.streamCandidates;
  }
  if (next.localFile?.fileUri?.startsWith('blob:')) {
    delete next.localFile;
  }
  return next;
};

const saveToDisk = async (get: () => QueueStore): Promise<void> => {
  try {
    const state = get();
    await store.set('queue.items', state.items);
    await store.set('queue.currentIndex', state.currentIndex);
    await store.set('queue.playOrder', state.playOrder);
    await store.set('queue.playCursor', state.playCursor);
    await store.set('queue.playNextTailId', state.playNextTailId);
    await store.save();
  } catch (error) {
    Logger.queue.error(`Failed to save queue: ${errorMessage(error)}`);
  }
};

let latestSave = Promise.resolve();

export const queueSaved = () => latestSave;

export const persistQueue = (get: () => QueueStore): void => {
  latestSave = latestSave.then(() => saveToDisk(get));
};

export const withPersistence = <T extends unknown[]>(
  get: () => QueueStore,
  fn: (...args: T) => void,
): ((...args: T) => void) => {
  return (...args: T) => {
    fn(...args);
    persistQueue(get);
  };
};

export const createPersistenceSlice: StateCreator<
  QueueStore,
  [],
  [],
  Pick<QueueStore, 'loadFromDisk'>
> = (set) => ({
  loadFromDisk: async () => {
    set({ isLoading: true });
    const items = (await store.get<QueueItem[]>('queue.items')) ?? [];
    const currentIndex = (await store.get<number>('queue.currentIndex')) ?? 0;

    const sanitizedIndex =
      currentIndex >= 0 && currentIndex < items.length ? currentIndex : 0;

    const resetItems = items.map((item) => ({
      ...item,
      status: 'idle' as const,
      error: undefined,
      track: dropDeadBlobSources(stripResolutionState(item.track)),
    }));

    const loadedQueue = { items: resetItems, currentIndex: sanitizedIndex };

    set({
      ...loadedQueue,
      ...(await loadPlayOrder(loadedQueue)),
      isReady: true,
      isLoading: false,
    });

    Logger.queue.info(`Loaded ${resetItems.length} items from disk`);
  },
});
