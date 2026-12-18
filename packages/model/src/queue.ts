import type { Track } from './index';

export type QueueItem = {
  id: string;
  track: Track;
  status: 'idle' | 'loading' | 'success' | 'error';
  error?: string;
  addedAtIso: string;
  // Smart Shuffle recommendations are mixed into the queue at a capped ratio;
  // user-added items have no origin for backwards compatibility.
  origin?: 'user' | 'smart';
};

export type RepeatMode = 'off' | 'all' | 'one';

export type PlayOrder = {
  itemIds: string[];
  currentIndex: number;
};

export type Queue = {
  items: QueueItem[];
  currentIndex: number;
  playOrder: PlayOrder;
};
