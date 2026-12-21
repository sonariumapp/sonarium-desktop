import { act, screen, waitFor } from '@testing-library/react';
import shuffle from 'lodash-es/shuffle';

import type { Track } from '@nuclearplayer/model';

import { initDiscoveryService } from '../services/discoveryService';
import { providersHost } from '../services/providersHost';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSettingsStore } from '../stores/settingsStore';
import { DiscoveryProviderBuilder } from '../test/builders/DiscoveryProviderBuilder';
import { QueueWrapper } from './Queue.test-wrapper';
import { SoundWrapper } from './Sound.test-wrapper';

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue(9100),
}));

vi.mock('lodash-es/shuffle', () => ({
  default: vi.fn(<T,>(list: T[]) => list),
}));

const toastError = vi.fn();
vi.mock('sonner', () => ({
  toast: { error: (...args: unknown[]) => toastError(...args) },
}));

const recommendedTrack: Track = {
  title: 'Recommended Track',
  artists: [{ name: 'Recommended Artist', roles: ['primary'] }],
  source: { provider: 'test', id: 'recommended-track' },
};

const getRecommendations = vi.fn().mockResolvedValue([recommendedTrack]);

describe('Discovery', () => {
  let cleanup: () => void;

  beforeEach(() => {
    cleanup = initDiscoveryService();
    providersHost.clear();
    useQueueStore.setState({
      items: [],
      currentIndex: 0,
      isReady: true,
      isLoading: false,
    });
    useSettingsStore.setState({ values: {} });
    getRecommendations.mockClear();
    toastError.mockClear();

    providersHost.register(
      new DiscoveryProviderBuilder()
        .withGetRecommendations(getRecommendations)
        .build(),
    );
  });

  afterEach(() => {
    cleanup();
  });

  it.each<{
    enabled: boolean;
    lastTrack: boolean;
    shouldAddTrack: boolean;
  }>([
    { enabled: false, lastTrack: false, shouldAddTrack: false },
    { enabled: false, lastTrack: true, shouldAddTrack: false },
    { enabled: true, lastTrack: false, shouldAddTrack: false },
    { enabled: true, lastTrack: true, shouldAddTrack: true },
  ])(
    'enabled: $enabled, last track: $lastTrack → adds track: $shouldAddTrack',
    async ({ enabled, lastTrack, shouldAddTrack }) => {
      useSettingsStore.setState({
        values: { 'core.playback.discovery': enabled },
      });

      await SoundWrapper.mount();
      await SoundWrapper.initAndPlay(lastTrack ? 2 : 0);
      SoundWrapper.fireCanPlay();

      await waitFor(() => {
        expect(useQueueStore.getState().items).toHaveLength(
          shouldAddTrack ? 4 : 3,
        );
      });
    },
  );

  describe('when enabled', () => {
    beforeEach(() => {
      useSettingsStore.setState({
        values: { 'core.playback.discovery': true },
      });
    });

    it('does not show the discovery button and does not add tracks when no discovery provider is registered', async () => {
      providersHost.clear();

      await SoundWrapper.mount();
      await SoundWrapper.initAndPlay(2);
      SoundWrapper.fireCanPlay();

      expect(
        screen.queryByTestId('player-discovery-button'),
      ).not.toBeInTheDocument();
      expect(useQueueStore.getState().items).toHaveLength(3);
    });

    it('shows an error toast when the discovery provider returns an error', async () => {
      getRecommendations.mockRejectedValueOnce(
        new Error('Provider API is down'),
      );

      await SoundWrapper.mount();
      await SoundWrapper.initAndPlay(2);
      SoundWrapper.fireCanPlay();

      await waitFor(() => {
        expect(toastError).toHaveBeenCalled();
      });
      expect(useQueueStore.getState().items).toHaveLength(3);
    });

    it('passes the fixed variety to the discovery provider regardless of stored settings', async () => {
      useSettingsStore.setState({
        values: {
          'core.playback.discovery': true,
          'core.playback.discoveryVariety': 0.1,
        },
      });

      await SoundWrapper.mount();
      await SoundWrapper.initAndPlay(2);
      SoundWrapper.fireCanPlay();

      await waitFor(() => {
        expect(getRecommendations).toHaveBeenCalled();
      });
      expect(getRecommendations).toHaveBeenCalledWith(expect.any(Array), {
        variety: 0.5,
        limit: 5,
      });
    });

    it('adds recommended tracks when the last item of the play order starts with shuffle on', async () => {
      SoundWrapper.initQueue();
      await SoundWrapper.mount();
      vi.mocked<(itemIds: string[]) => string[]>(shuffle).mockReturnValueOnce([
        'item-track-3',
        'item-track-2',
      ]);
      // The mobile-only strip unmounted the desktop bar whose buttons drove
      // these steps; toggle the shuffle setting and advance the queue store
      // directly.
      act(() => {
        useSettingsStore.setState({
          values: {
            ...useSettingsStore.getState().values,
            'core.playback.shuffle': true,
          },
        });
      });
      act(() => {
        useQueueStore.getState().goToNext();
      });
      act(() => {
        useQueueStore.getState().goToNext();
      });

      await SoundWrapper.playCurrentItem();
      SoundWrapper.fireCanPlay();

      expect(
        await QueueWrapper.findItemByTitle('Recommended Track'),
      ).toBeInTheDocument();
    });

    it('does not ask for recommendations when the last item of the visible queue starts before the end of the play order', async () => {
      SoundWrapper.initQueue();
      await SoundWrapper.mount();
      vi.mocked<(itemIds: string[]) => string[]>(shuffle).mockReturnValueOnce([
        'item-track-3',
        'item-track-2',
      ]);
      act(() => {
        useSettingsStore.setState({
          values: {
            ...useSettingsStore.getState().values,
            'core.playback.shuffle': true,
          },
        });
      });
      act(() => {
        useQueueStore.getState().goToNext();
      });

      await SoundWrapper.playCurrentItem();
      SoundWrapper.fireCanPlay();

      expect(getRecommendations).not.toHaveBeenCalled();
    });
  });
});
