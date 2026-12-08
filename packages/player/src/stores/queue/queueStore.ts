import { create } from 'zustand';

import { playbackSettings } from '../../services/playbackSettings';
import {
  refreshTrackPlayCounts,
  shufflePickForItems,
} from '../../services/shufflePlayCounts';
import { createCandidatesSlice } from './actions/candidates';
import { createEditingSlice } from './actions/editing';
import { createNavigationSlice } from './actions/navigation';
import { createPersistenceSlice } from './persistence';
import { PlayOrder } from './playOrder';
import type { QueueStore } from './types';

export const useQueueStore = create<QueueStore>()((...args) => ({
  items: [],
  currentIndex: 0,
  playOrder: [],
  playCursor: 0,
  playNextTailId: null,
  isReady: false,
  isLoading: false,
  ...createPersistenceSlice(...args),
  ...createEditingSlice(...args),
  ...createCandidatesSlice(...args),
  ...createNavigationSlice(...args),
}));

const applyShuffledPlayOrder = async (): Promise<void> => {
  const { items, currentIndex } = useQueueStore.getState();
  if (playbackSettings.shuffleMode !== 'random') {
    await refreshTrackPlayCounts();
  }
  const playOrder = PlayOrder.fromQueue(items, currentIndex).shuffle(
    shufflePickForItems(items),
  );
  useQueueStore.setState({
    playOrder: playOrder.itemIds,
    playCursor: playOrder.cursor,
    playNextTailId: playOrder.playNextTailId,
  });
};

playbackSettings.onShuffleChange((shuffleEnabled) => {
  if (shuffleEnabled) {
    void applyShuffledPlayOrder();
    return;
  }
  useQueueStore.setState({
    playOrder: [],
    playCursor: 0,
    playNextTailId: null,
  });
});

export const initializeQueueStore = async (): Promise<void> => {
  await useQueueStore.getState().loadFromDisk();
};
