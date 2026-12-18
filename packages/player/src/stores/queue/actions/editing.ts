import { produce } from 'immer';
import takeWhile from 'lodash-es/takeWhile';
import { v4 as uuidv4 } from 'uuid';
import { StateCreator } from 'zustand';

import type { QueueItem, Track } from '@nuclearplayer/model';
import { stripResolutionState } from '@nuclearplayer/model';

import { Logger } from '../../../services/logger';
import { playbackSettings } from '../../../services/playbackSettings';
import {
  cachedRecentTrackKeys,
  shufflePickForItems,
} from '../../../services/shufflePlayCounts';
import { fillSmartShuffleQueue } from '../../../services/smartShuffle';
import {
  clearAllOfflineBypass,
  clearOfflineBypass,
} from '../../../services/streamResolution/offlineBypass';
import { revokeRemovedQueueItemBlobUrls } from '../../../utils/blobUrls';
import { useSoundStore } from '../../soundStore';
import { withPersistence } from '../persistence';
import { orderQueueItems, PlayOrder } from '../playOrder';
import { sequenceShuffle, trackIdentityKey } from '../shuffleSequencing';
import type { QueueStore } from '../types';

const createQueueItem = (
  track: Track,
  origin?: QueueItem['origin'],
): QueueItem => ({
  id: uuidv4(),
  track: stripResolutionState(track),
  status: 'idle',
  addedAtIso: new Date().toISOString(),
  ...(origin ? { origin } : {}),
});

const updatePlayOrder = (
  state: QueueStore,
  update: (playOrder: PlayOrder) => PlayOrder,
) => {
  if (!playbackSettings.shuffleEnabled) {
    return;
  }
  const playOrder = update(
    new PlayOrder(state.playOrder, state.playCursor, state.playNextTailId),
  );
  state.playOrder = playOrder.itemIds;
  state.playCursor = playOrder.cursor;
  state.playNextTailId = playOrder.playNextTailId;
  if (playOrder.itemIds.length > 0) {
    state.currentIndex = state.items.findIndex(
      (item) => item.id === playOrder.currentItemId,
    );
  }
};

const insertTracks = (state: QueueStore, tracks: Track[], index: number) => {
  const newItems = tracks.map((track) => createQueueItem(track));
  state.items.splice(index, 0, ...newItems);

  if (index <= state.currentIndex) {
    state.currentIndex += newItems.length;
  }

  return newItems.map((item) => item.id);
};

export const createEditingSlice: StateCreator<
  QueueStore,
  [],
  [],
  Pick<
    QueueStore,
    | 'addToQueue'
    | 'addNext'
    | 'addAt'
    | 'addSmartRecommendations'
    | 'removeByIds'
    | 'removeByIndices'
    | 'clearQueue'
    | 'shuffleQueue'
    | 'reorder'
    | 'moveBefore'
  >
> = (set, get) => ({
  addToQueue: withPersistence(get, (tracks: Track[]) => {
    set(
      produce((state: QueueStore) => {
        const newItems = tracks.map((track) => createQueueItem(track));
        state.items.push(...newItems);
        const newItemIds = newItems.map((item) => item.id);
        const previousItemId =
          state.playNextTailId ?? state.items[state.currentIndex]?.id ?? null;
        updatePlayOrder(state, (playOrder) =>
          playOrder.shuffleIn(
            newItemIds,
            shufflePickForItems(state.items, previousItemId),
          ),
        );
      }),
    );
    Logger.queue.debug(`Added ${tracks.length} tracks to queue`);
  }),

  addNext: withPersistence(get, (tracks: Track[]) => {
    set(
      produce((state: QueueStore) => {
        const newItemIds = insertTracks(state, tracks, state.currentIndex + 1);
        updatePlayOrder(state, (playOrder) => playOrder.playNext(newItemIds));
      }),
    );
  }),

  addAt: withPersistence(get, (tracks: Track[], index: number) => {
    set(
      produce((state: QueueStore) => {
        const newItemIds = insertTracks(state, tracks, index);
        const previousItemId =
          state.playNextTailId ?? state.items[state.currentIndex]?.id ?? null;
        updatePlayOrder(state, (playOrder) =>
          playOrder.shuffleIn(
            newItemIds,
            shufflePickForItems(state.items, previousItemId),
          ),
        );
      }),
    );
  }),

  addSmartRecommendations: withPersistence(get, (tracks: Track[]) => {
    set(
      produce((state: QueueStore) => {
        const existingKeys = new Set(
          state.items.map((item) => trackIdentityKey(item.track)),
        );
        const ownCount = state.items.filter(
          (item) => item.origin !== 'smart',
        ).length;
        const smartCount = state.items.length - ownCount;
        const capacity = Math.max(0, Math.floor(ownCount / 2) - smartCount);
        if (capacity <= 0) {
          return;
        }
        const newItems: QueueItem[] = [];
        for (const track of tracks) {
          if (newItems.length >= capacity) {
            break;
          }
          const key = trackIdentityKey(track);
          if (existingKeys.has(key)) {
            continue;
          }
          existingKeys.add(key);
          newItems.push(createQueueItem(track, 'smart'));
        }
        if (newItems.length === 0) {
          return;
        }
        const previousItemId =
          state.playNextTailId ?? state.items[state.currentIndex]?.id ?? null;
        state.items.push(...newItems);
        updatePlayOrder(state, (playOrder) =>
          playOrder.shuffleIn(
            newItems.map((item) => item.id),
            shufflePickForItems(state.items, previousItemId),
          ),
        );
      }),
    );
  }),

  removeByIds: withPersistence(get, (ids: string[]) => {
    const currentItem = get().getCurrentItem();
    const currentItemRemoved = currentItem && ids.includes(currentItem.id);
    const idsSet = new Set(ids);
    const removedItems = get().items.filter((item) => idsSet.has(item.id));

    set(
      produce((state: QueueStore) => {
        const removedBeforeCurrent = state.items
          .slice(0, state.currentIndex)
          .filter((item) => idsSet.has(item.id)).length;

        state.items = state.items.filter((item) => !idsSet.has(item.id));
        state.currentIndex = Math.max(
          0,
          state.currentIndex - removedBeforeCurrent,
        );

        if (state.currentIndex >= state.items.length) {
          state.currentIndex = Math.max(0, state.items.length - 1);
        }

        updatePlayOrder(state, (playOrder) => playOrder.remove(ids));
      }),
    );

    if (currentItemRemoved || get().items.length === 0) {
      useSoundStore.getState().stop();
    }
    revokeRemovedQueueItemBlobUrls(removedItems, get().items);
    // Imported local files are user files, not cache: removing a queue row
    // never deletes them. Storage cleanup is an explicit action.
    for (const id of ids) {
      clearOfflineBypass(id);
    }
  }),

  removeByIndices: (indices: number[]) => {
    const indicesSet = new Set(indices);
    const { items, removeByIds } = get();
    removeByIds(
      items.filter((_, index) => indicesSet.has(index)).map((item) => item.id),
    );
  },

  clearQueue: withPersistence(get, () => {
    const items = get().items;
    const itemCount = items.length;
    clearAllOfflineBypass();
    set({
      items: [],
      currentIndex: 0,
      playOrder: [],
      playCursor: 0,
      playNextTailId: null,
    });
    useSoundStore.getState().stop();
    // Play All / handoff pull clear the queue and immediately re-add the same
    // tracks (blob URLs included), so revoke only what stays unqueued.
    window.setTimeout(() => {
      revokeRemovedQueueItemBlobUrls(items, get().items);
    }, 2000);
    Logger.queue.info(`Cleared queue (${itemCount} items removed)`);
  }),

  shuffleQueue: withPersistence(get, (shuffleAll = false) => {
    const { items, currentIndex } = get();
    if (items.length <= 1) {
      return;
    }

    if (playbackSettings.shuffleEnabled) {
      const baseOrder = PlayOrder.fromQueue(items, currentIndex);
      const pick = shufflePickForItems(
        items,
        shuffleAll ? undefined : items[currentIndex]?.id,
      );
      const nextOrder = shuffleAll
        ? baseOrder.shuffleAll(pick)
        : baseOrder.shuffle(pick);
      const nextIndex = items.findIndex(
        (item) => item.id === nextOrder.currentItemId,
      );
      set({
        currentIndex: nextIndex === -1 ? 0 : nextIndex,
        playOrder: nextOrder.itemIds,
        playCursor: nextOrder.cursor,
        playNextTailId: nextOrder.playNextTailId,
      });
      if (playbackSettings.shuffleMode === 'smart') {
        void fillSmartShuffleQueue();
      }
      return;
    }

    const copy = [...items];
    const currentId = items[currentIndex]?.id;
    const rest = shuffleAll
      ? copy
      : copy.filter((item) => item.id !== currentId);
    for (let i = rest.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [rest[i], rest[j]] = [rest[j], rest[i]];
    }
    const pickedIds = [
      ...(shuffleAll ? [] : [currentId!]),
      ...rest.map((item) => item.id),
    ];
    const orderedIds = sequenceShuffle(pickedIds, items, {
      recentKeys: cachedRecentTrackKeys(),
    });
    const orderedItems = orderQueueItems(items, orderedIds);
    set({
      items: orderedItems,
      currentIndex: 0,
    });
  }),

  reorder: withPersistence(get, (fromIndex: number, toIndex: number) => {
    set(
      produce((state: QueueStore) => {
        const [movedItem] = state.items.splice(fromIndex, 1);
        state.items.splice(toIndex, 0, movedItem);

        if (state.currentIndex === fromIndex) {
          state.currentIndex = toIndex;
        } else if (
          fromIndex < state.currentIndex &&
          toIndex >= state.currentIndex
        ) {
          state.currentIndex -= 1;
        } else if (
          fromIndex > state.currentIndex &&
          toIndex <= state.currentIndex
        ) {
          state.currentIndex += 1;
        }
      }),
    );
  }),

  moveBefore: withPersistence(
    get,
    (itemId: string, beforeItemId: string | null) => {
      const movedItem = get().getItemById(itemId);
      if (!movedItem || itemId === beforeItemId) {
        return;
      }
      const state = get();
      if (playbackSettings.shuffleEnabled && state.playOrder.length > 0) {
        const nextOrder = new PlayOrder(
          state.playOrder,
          state.playCursor,
          state.playNextTailId,
        ).moveBefore(itemId, beforeItemId);
        set({
          playOrder: nextOrder.itemIds,
          playCursor: nextOrder.cursor,
          playNextTailId: nextOrder.playNextTailId,
        });
        return;
      }

      const currentItemId = state.getCurrentItem()?.id;

      const otherItems = state.items.filter((item) => item.id !== itemId);
      const itemsBefore = takeWhile(
        otherItems,
        (item) => item.id !== beforeItemId,
      );
      const itemsAfter = otherItems.slice(itemsBefore.length);
      const items = [...itemsBefore, movedItem, ...itemsAfter];

      set({
        items,
        currentIndex: items.findIndex((item) => item.id === currentItemId),
      });
    },
  ),
});
