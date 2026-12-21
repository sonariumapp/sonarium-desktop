import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { usePersonalizedFeedStore } from '../../services/personalizedFeed';
import { providersHost } from '../../services/providersHost';
import { DiscoveryProviderBuilder } from '../../test/builders/DiscoveryProviderBuilder';
import { createQueueItem } from '../../test/fixtures/queue';
import { resetInMemoryTauriStore } from '../../test/utils/inMemoryTauriStore';
import { useSettingsStore } from '../settingsStore';
import { queueSaved } from './persistence';
import { initializeQueueStore, useQueueStore } from './queueStore';

const commandMocks = await vi.hoisted(async () => {
  const { TauriCommandMocks } = await import('../../test/utils/commandMocks');
  return new TauriCommandMocks();
});

vi.mock('../../services/tauri/bindings', () => commandMocks.moduleFactory());

const playedEntry = (title: string, plays: number) => ({
  title,
  artists: ['Test Artist'],
  artworkUrl: null,
  msPlayed: plays * 1000,
  plays,
});

const makeTrack = (
  title: string,
  artist = 'Test Artist',
  albumTitle?: string,
) => ({
  title,
  artists: [{ name: artist, roles: ['primary'] }],
  ...(albumTitle
    ? {
        album: {
          title: albumTitle,
          source: { provider: 'test', id: `album:${albumTitle}` },
        },
      }
    : {}),
  source: { provider: 'test', id: `track:${title}` },
});

const queueTitles = (items: { track: { title: string } }[]) =>
  items.map((item) => item.track.title);

const currentTitles = () => {
  const titleById = new Map(
    useQueueStore.getState().items.map((item) => [item.id, item.track.title]),
  );
  return useQueueStore.getState().playOrder.map((id) => titleById.get(id));
};

const recentEntry = (title: string, artist = 'Test Artist') => ({
  playId: `play-${title}`,
  title,
  artists: [artist],
  albumTitle: null,
  durationMs: null,
  artworkUrl: null,
  provider: null,
  providerId: null,
  startedAt: Date.now(),
  msPlayed: 180000,
  endReason: null,
  endPositionMs: null,
});

describe('queue shuffle modes', () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    commandMocks.reset();
    commandMocks
      .command('historyFetch')
      .mockResolvedValue({ items: [], total: 0 });
    providersHost.clear();
    usePersonalizedFeedStore.getState().clearFeed();
    useQueueStore.setState(useQueueStore.getInitialState());
    useSettingsStore.setState({ values: {} });
    // Constant rng makes weighted picks deterministic: strict order by weight.
    vi.spyOn(Math, 'random').mockReturnValue(0.5);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('orders the shuffled queue least-played first in explore mode', async () => {
    commandMocks
      .command('historyTopTracks')
      .mockResolvedValue([
        playedEntry('A', 100),
        playedEntry('B', 3),
        playedEntry('C', 0),
        playedEntry('D', 100),
        playedEntry('E', 100),
      ]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D', 'E'].map((title) => createQueueItem(title).track),
      );
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });

    await vi.waitFor(() =>
      expect(currentTitles()).toEqual(['A', 'C', 'B', 'D', 'E']),
    );

    // The current item keeps the first slot, the rest follow play counts.
    expect(currentTitles()).toEqual(['A', 'C', 'B', 'D', 'E']);
  });

  it('blends play counts into the order in balanced mode', async () => {
    commandMocks
      .command('historyTopTracks')
      .mockResolvedValue([
        playedEntry('A', 50),
        playedEntry('B', 0),
        playedEntry('C', 50),
        playedEntry('D', 50),
        playedEntry('E', 50),
      ]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D', 'E'].map((title) => createQueueItem(title).track),
      );
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'balanced',
      },
    });

    await vi.waitFor(() =>
      expect(currentTitles()).toEqual(['A', 'B', 'C', 'D', 'E']),
    );

    expect(currentTitles()).toEqual(['A', 'B', 'C', 'D', 'E']);
  });

  it('does not consult history in random mode', async () => {
    useQueueStore
      .getState()
      .addToQueue(['A', 'B', 'C'].map((title) => createQueueItem(title).track));
    useSettingsStore.setState({
      values: { 'core.playback.shuffle': true },
    });

    await vi.waitFor(() =>
      expect(useQueueStore.getState().playOrder).toHaveLength(3),
    );

    expect(commandMocks.command('historyTopTracks')).not.toHaveBeenCalled();
    expect(commandMocks.command('historyFetch')).not.toHaveBeenCalled();
    expect(currentTitles()).toHaveLength(3);
  });

  it('keeps a valid order while explore play counts load and preserves edits made meanwhile', async () => {
    let resolveHistory:
      | ((entries: Array<Record<string, unknown>>) => void)
      | undefined;
    commandMocks.command('historyTopTracks').mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveHistory = resolve;
        }),
    );
    useQueueStore
      .getState()
      .addToQueue(['A', 'B', 'C'].map((title) => createQueueItem(title).track));
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });
    await vi.waitFor(() => expect(resolveHistory).toBeDefined());

    const immediate = useQueueStore.getState();
    expect(immediate.playOrder).toHaveLength(3);
    expect(immediate.playOrder[immediate.playCursor]).toBe(
      immediate.getCurrentItem()?.id,
    );

    useQueueStore.getState().goToNext();
    useQueueStore.getState().addNext([createQueueItem('Extra').track]);
    const edited = useQueueStore.getState();
    expect(edited.currentIndex).toBeGreaterThanOrEqual(0);
    expect(edited.playNextTailId).not.toBeNull();

    resolveHistory?.([
      playedEntry('A', 100),
      playedEntry('B', 100),
      playedEntry('C', 0),
      playedEntry('Extra', 100),
    ]);
    await new Promise((resolve) => setTimeout(resolve, 0));

    const after = useQueueStore.getState();
    expect(after.playOrder).toEqual(edited.playOrder);
    expect(after.playCursor).toEqual(edited.playCursor);
    expect(after.playNextTailId).toEqual(edited.playNextTailId);
    expect(after.currentIndex).toEqual(edited.currentIndex);
  });

  it('re-shuffles the whole queue by play count on shuffleQueue in explore mode', async () => {
    commandMocks
      .command('historyTopTracks')
      .mockResolvedValue([
        playedEntry('A', 100),
        playedEntry('B', 3),
        playedEntry('C', 0),
        playedEntry('D', 100),
        playedEntry('E', 100),
      ]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D', 'E'].map((title) => createQueueItem(title).track),
      );
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });
    await vi.waitFor(() =>
      expect(currentTitles()).toEqual(['A', 'C', 'B', 'D', 'E']),
    );

    useQueueStore.getState().shuffleQueue(true);

    expect(currentTitles()).toEqual(['C', 'B', 'A', 'D', 'E']);
    expect(useQueueStore.getState().currentIndex).toBe(
      useQueueStore
        .getState()
        .items.findIndex((item) => item.track.title === 'C'),
    );
  });

  it('avoids same-artist and same-album neighbours when shuffling', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    useQueueStore
      .getState()
      .addToQueue([
        makeTrack('A', 'X', 'One'),
        makeTrack('B', 'X', 'One'),
        makeTrack('C', 'Y', 'Two'),
        makeTrack('D', 'Z', 'Three'),
      ]);
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'balanced',
      },
    });

    await vi.waitFor(() =>
      expect(currentTitles()).toEqual(['A', 'C', 'B', 'D']),
    );

    const state = useQueueStore.getState();
    const byId = new Map(state.items.map((item) => [item.id, item]));
    const artistById = (id: string) =>
      byId.get(id)?.track.artists?.[0]?.name ?? '';
    for (let index = 1; index < state.playOrder.length; index++) {
      expect(artistById(state.playOrder[index - 1]!)).not.toBe(
        artistById(state.playOrder[index]!),
      );
    }
  });

  it('defers recently played tracks in history-aware shuffle modes', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    commandMocks.command('historyFetch').mockResolvedValue({
      items: [recentEntry('A', 'Artist A'), recentEntry('B', 'Artist B')],
      total: 2,
    });
    useQueueStore
      .getState()
      .addToQueue([
        makeTrack('A', 'Artist A'),
        makeTrack('B', 'Artist B'),
        makeTrack('C', 'Artist C'),
        makeTrack('D', 'Artist D'),
      ]);
    useQueueStore.setState({ currentIndex: 3 });
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });

    await vi.waitFor(() =>
      expect(currentTitles()).toEqual(['D', 'C', 'A', 'B']),
    );
  });

  it('mixes capped related recommendations into the queue in smart mode', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    const getRecommendations = vi
      .fn()
      .mockResolvedValue(
        Array.from({ length: 8 }, (_, index) =>
          makeTrack(`Rec ${index + 1}`, `Rec Artist ${index + 1}`),
        ),
      );
    providersHost.register(
      new DiscoveryProviderBuilder()
        .withGetRecommendations(getRecommendations)
        .build(),
    );
    useQueueStore
      .getState()
      .addToQueue([
        makeTrack('Own 1', 'Own Artist 1', 'Own Album 1'),
        makeTrack('Own 2', 'Own Artist 2', 'Own Album 2'),
        makeTrack('Own 3', 'Own Artist 3', 'Own Album 3'),
        makeTrack('Own 4', 'Own Artist 4', 'Own Album 4'),
      ]);
    useQueueStore.setState({ currentIndex: 1 });
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'smart',
      },
    });

    await vi.waitFor(() =>
      expect(useQueueStore.getState().items).toHaveLength(6),
    );

    const state = useQueueStore.getState();
    const ownItems = state.items.filter((item) => item.origin !== 'smart');
    const smartItems = state.items.filter((item) => item.origin === 'smart');
    expect(ownItems).toHaveLength(4);
    expect(smartItems).toHaveLength(2);
    expect(getRecommendations).toHaveBeenCalledTimes(1);
    expect(getRecommendations.mock.calls[0]?.[1]).toMatchObject({
      variety: 0.5,
    });
    expect(state.getCurrentItem()?.track.title).toBe('Own 2');
    expect(new Set(state.playOrder)).toEqual(
      new Set(state.items.map((item) => item.id)),
    );
    expect(state.playOrder[state.playCursor]).toBe(state.getCurrentItem()?.id);
    const smartIds = new Set(smartItems.map((item) => item.id));
    for (let index = 1; index < state.playOrder.length; index++) {
      expect(
        smartIds.has(state.playOrder[index - 1]!) &&
          smartIds.has(state.playOrder[index]!),
      ).toBe(false);
    }
  });

  it('falls back to personalized feed recommendations in smart mode', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    usePersonalizedFeedStore.setState({
      feed: {
        seedArtists: ['Own Artist 1'],
        recommendedTracks: [1, 2].map((index) => ({
          track: makeTrack(`Feed Rec ${index}`, `Feed Artist ${index}`),
          reason: 'test',
          seedArtist: 'Own Artist 1',
        })),
        artistShelves: [],
        similarArtists: [],
        albums: [],
        mixes: [],
        updatedAtMs: Date.now(),
      },
    });
    useQueueStore
      .getState()
      .addToQueue([
        makeTrack('Own 1', 'Own Artist 1'),
        makeTrack('Own 2', 'Own Artist 2'),
      ]);
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'smart',
      },
    });

    await vi.waitFor(() =>
      expect(
        useQueueStore
          .getState()
          .items.filter((item) => item.origin === 'smart'),
      ).toHaveLength(1),
    );

    const smartItems = useQueueStore
      .getState()
      .items.filter((item) => item.origin === 'smart');
    expect(queueTitles(smartItems)).toEqual(['Feed Rec 1']);
  });

  it('keeps a shuffle cycle unique across queue mutations', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D', 'E'].map((title, index) =>
          makeTrack(title, `Artist ${index}`),
        ),
      );
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });
    await vi.waitFor(() =>
      expect(useQueueStore.getState().playOrder).toHaveLength(5),
    );

    const firstId = useQueueStore.getState().getCurrentItem()!.id;
    useQueueStore.getState().goToNext();
    const secondId = useQueueStore.getState().getCurrentItem()!.id;
    expect(secondId).not.toBe(firstId);

    useQueueStore.getState().addToQueue([makeTrack('F', 'Artist F')]);
    let state = useQueueStore.getState();
    expect(state.playOrder).toHaveLength(6);
    expect(new Set(state.playOrder)).toEqual(
      new Set(state.items.map((item) => item.id)),
    );
    expect(state.playOrder.slice(0, 2)).toEqual([firstId, secondId]);

    const removedId = state.playOrder[2]!;
    const removedTitle = state.items.find((item) => item.id === removedId)!
      .track.title;
    useQueueStore.getState().removeByIds([removedId]);
    state = useQueueStore.getState();
    expect(state.playOrder).toHaveLength(5);
    expect(new Set(state.playOrder)).toEqual(
      new Set(state.items.map((item) => item.id)),
    );
    expect(state.getCurrentItem()?.id).toBe(secondId);

    const played = [state.getCurrentItem()!.track.title];
    while (!useQueueStore.getState().isCurrentItemLastToPlay()) {
      useQueueStore.getState().goToNext();
      played.push(useQueueStore.getState().getCurrentItem()!.track.title);
    }
    expect(new Set(played).size).toBe(played.length);
    expect(played).not.toContain(removedTitle);
  });

  it('covers the queue once per cycle across repeat-all wraps', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D', 'E'].map((title, index) =>
          makeTrack(title, `Artist ${index}`),
        ),
      );
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
        'core.playback.repeat': 'all',
      },
    });
    await vi.waitFor(() =>
      expect(useQueueStore.getState().playOrder).toHaveLength(5),
    );

    const firstCycle = [useQueueStore.getState().getCurrentItem()!.track.title];
    for (let index = 0; index < 4; index++) {
      useQueueStore.getState().goToNext();
      firstCycle.push(useQueueStore.getState().getCurrentItem()!.track.title);
    }
    expect(new Set(firstCycle).size).toBe(5);

    useQueueStore.getState().goToNext();
    const secondCycle = [
      useQueueStore.getState().getCurrentItem()!.track.title,
    ];
    for (let index = 0; index < 4; index++) {
      useQueueStore.getState().goToNext();
      secondCycle.push(useQueueStore.getState().getCurrentItem()!.track.title);
    }
    expect(new Set(secondCycle).size).toBe(5);
  });

  it('persists the shuffle order across restarts and restores the original order when disabled', async () => {
    commandMocks.command('historyTopTracks').mockResolvedValue([]);
    useQueueStore
      .getState()
      .addToQueue(
        ['A', 'B', 'C', 'D'].map((title) => createQueueItem(title).track),
      );
    const originalIds = useQueueStore.getState().items.map((item) => item.id);
    useQueueStore.setState({ currentIndex: 2 });
    useSettingsStore.setState({
      values: {
        'core.playback.shuffle': true,
        'core.playback.shuffleMode': 'explore',
      },
    });
    await vi.waitFor(() =>
      expect(useQueueStore.getState().playOrder).toHaveLength(4),
    );
    const saved = useQueueStore.getState();
    expect(saved.getCurrentItem()?.track.title).toBe('C');
    expect(saved.playOrder[0]).toBe(saved.getCurrentItem()?.id);
    const savedOrder = [...saved.playOrder];
    const savedCursor = saved.playCursor;
    await queueSaved();

    useQueueStore.setState(useQueueStore.getInitialState());
    await initializeQueueStore();
    const restored = useQueueStore.getState();
    expect(restored.items.map((item) => item.id)).toEqual(originalIds);
    expect(restored.playOrder).toEqual(savedOrder);
    expect(restored.playCursor).toBe(savedCursor);
    expect(restored.getCurrentItem()?.track.title).toBe('C');

    useSettingsStore.setState({
      values: { 'core.playback.shuffle': false },
    });
    expect(useQueueStore.getState().playOrder).toEqual([]);
    expect(useQueueStore.getState().getCurrentItem()?.track.title).toBe('C');
    await queueSaved();

    useQueueStore.setState(useQueueStore.getInitialState());
    await initializeQueueStore();
    const restoredPlain = useQueueStore.getState();
    expect(restoredPlain.playOrder).toEqual([]);
    expect(restoredPlain.currentIndex).toBe(2);
    expect(restoredPlain.items.map((item) => item.id)).toEqual(originalIds);
    expect(restoredPlain.getCurrentItem()?.track.title).toBe('C');
  });
});
