import { useCallback, useEffect, useRef } from 'react';

import type { Queue } from '@nuclearplayer/model';
import type { ConnectionStatus } from '@nuclearplayer/ui';

import { fetchJSON } from './remoteApi';
import type { PlaybackState, SettingsState } from './remoteStore';
import { useRemoteStore } from './remoteStore';

export const useInitialSync = (connectionStatus: ConnectionStatus) => {
  const refetchAll = useCallback(async () => {
    const { setQueue, setPlayback, setSettings, setSynced } =
      useRemoteStore.getState();

    try {
      const [queue, playback, settings] = await Promise.all([
        fetchJSON<Queue>('/api/v1/queue'),
        fetchJSON<PlaybackState>('/api/v1/playback'),
        fetchJSON<SettingsState>('/api/v1/settings'),
      ]);

      setQueue(queue);
      setPlayback(playback);
      setSettings(settings);
      setSynced(true);
    } catch (error) {
      console.error('Initial sync failed:', error);
    }
  }, []);

  const prevStatus = useRef(connectionStatus);

  useEffect(() => {
    if (
      prevStatus.current !== 'connected' &&
      connectionStatus === 'connected'
    ) {
      refetchAll();
    }
    prevStatus.current = connectionStatus;
  }, [connectionStatus, refetchAll]);
};
