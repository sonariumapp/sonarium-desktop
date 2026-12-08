import { useEffect, useRef } from 'react';

import type { QueueItem } from '@nuclearplayer/model';

import { streamResolution } from '../services/streamResolution';
import { isOfflineBypassed } from '../services/streamResolution/offlineBypass';
import { useQueueStore } from '../stores/queue/queueStore';
import { useStreamRecovery } from './useStreamRecovery';

const buildResolutionKey = (item: QueueItem): string => {
  const headCandidate = item.track.streamCandidates?.[0];
  return [
    item.id,
    headCandidate?.id,
    headCandidate?.failed,
    isOfflineBypassed(item.id),
  ].join(':');
};

export const useStreamResolution = (): void => {
  const resolutionKeyRef = useRef<string | null>(null);
  const lastItemIdRef = useRef<string | null>(null);
  const lastHeadCandidateIdRef = useRef<string | undefined>(undefined);
  const isFirstResolutionRef = useRef(true);

  useStreamRecovery();

  useEffect(() => {
    const onCurrentItemChanged = (currentItem: QueueItem | undefined): void => {
      if (!currentItem) {
        // Queue cleared: the next item added is not a playback advance.
        lastItemIdRef.current = null;
        resolutionKeyRef.current = null;
        return;
      }

      const resolutionKey = buildResolutionKey(currentItem);
      if (resolutionKey === resolutionKeyRef.current) {
        return;
      }
      const headCandidateId = currentItem.track.streamCandidates?.[0]?.id;
      const offlineBypassed = isOfflineBypassed(currentItem.id);
      const prevItemId = lastItemIdRef.current;
      const prevHeadCandidateId = lastHeadCandidateIdRef.current;
      resolutionKeyRef.current = resolutionKey;
      lastItemIdRef.current = currentItem.id;
      lastHeadCandidateIdRef.current = headCandidateId;

      if (currentItem.status === 'loading') {
        return;
      }

      // Do not re-resolve and restart an already-playing ('success') track just
      // because metadata/candidates were backfilled onto a track that previously
      // had no head candidate (e.g. Stream Picker search on a legacy offline file).
      if (
        prevItemId === currentItem.id &&
        currentItem.status === 'success' &&
        !prevHeadCandidateId &&
        Boolean(headCandidateId) &&
        !offlineBypassed
      ) {
        return;
      }

      // Only auto-play when the current item replaced another current item.
      // Adding a track to an empty queue (notably "play next" with nothing
      // playing) must queue it, not start playback.
      const autoPlay = !isFirstResolutionRef.current && prevItemId !== null;
      isFirstResolutionRef.current = false;
      void streamResolution.resolve(currentItem, { autoPlay });
    };

    const unsubscribe = useQueueStore.subscribe((state) => {
      onCurrentItemChanged(state.getCurrentItem());
    });

    onCurrentItemChanged(useQueueStore.getState().getCurrentItem());

    return unsubscribe;
  }, []);
};
