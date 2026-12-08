import { useNavigate } from '@tanstack/react-router';
import {
  Activity,
  ArrowRight,
  Bookmark,
  ChevronLeft,
  ChevronRight,
  Dices,
  Flame,
  Headphones,
  Heart,
  Layers,
  Loader2,
  Moon,
  Music2,
  Play,
  Plus,
  Radio,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Sunset,
} from 'lucide-react';
import {
  FC,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';
import {
  pickArtwork,
  type PlaylistIndexEntry,
  type PlaylistIndexNode,
  type Track,
} from '@nuclearplayer/model';
import {
  Badge,
  Box,
  Button,
  Card,
  CardGrid,
  EmptyState,
  Input,
  Mosaic,
  Popover,
  StatChip,
} from '@nuclearplayer/ui';

import { haptic } from '../../../services/androidMediaBridge';
import { spinForgottenGem } from '../../../services/endlessRadio';
import {
  useMobileEnhancementsStore,
  type DashboardShelfLayout,
} from '../../../services/mobileEnhancements';
import {
  parseCustomSeeds,
  playOrSaveRecommendedMix,
  playRecommendedAlbum,
  playSimilarArtistMix,
  usePersonalizedFeedStore,
  type PersonalizedAlbumCard,
  type PersonalizedArtistCard,
  type PersonalizedMixCard,
} from '../../../services/personalizedFeed';
import { playbackManager } from '../../../services/playback';
import { commands } from '../../../services/tauri/bindings';
import {
  computeListeningPersona,
  computeListeningStreak,
  useWrappedStatsStore,
} from '../../../services/wrappedStats';
import { useFavoritesStore } from '../../../stores/favoritesStore';
import { usePlaylistStore } from '../../../stores/playlistStore';
import { useQueueStore } from '../../../stores/queue/queueStore';
import { useSettingsModalStore } from '../../../stores/settingsModalStore';
import { isAndroidRuntime } from '../../../utils/runtime';
import {
  DashboardQuietAction,
  DashboardSectionHeader,
} from './DashboardSectionHeader';
import { JumpBackInSection, type JumpBackItem } from './JumpBackInSection';

const greetingForHour = (hour: number): { text: string; icon: ReactNode } => {
  if (hour >= 0 && hour < 5) {
    return { text: 'Late Night Session', icon: <Moon size={18} /> };
  }
  if (hour >= 5 && hour < 12) {
    return { text: 'Good Morning', icon: <Sunset size={18} /> };
  }
  if (hour >= 12 && hour < 18) {
    return { text: 'Good Afternoon', icon: <Sun size={18} /> };
  }
  return { text: 'Good Evening', icon: <Moon size={18} /> };
};

const personaIcon = (title: string): ReactNode => {
  if (title.includes('Dreamer') || title.includes('Owl')) {
    return <Moon size={13} />;
  }
  if (title.includes('Bird')) {
    return <Sunset size={13} />;
  }
  if (title.includes('Cruiser')) {
    return <Sun size={13} />;
  }
  return <Headphones size={13} />;
};

const flattenPlaylists = (nodes: PlaylistIndexNode[]): PlaylistIndexEntry[] => {
  const out: PlaylistIndexEntry[] = [];
  for (const node of nodes) {
    if (node.kind === 'playlist') {
      out.push(node);
    } else if (node.kind === 'folder') {
      out.push(...node.playlists);
    }
  }
  return out;
};

// Matches @nuclearplayer/ui CardGrid (minmax(10rem, 1fr), gap-4 = 16px, pr-2 = 8px)
const computeGridCols = (
  width: number,
  minCardWidth = 160,
  gap = 16,
): number => {
  if (!Number.isFinite(width) || width <= 0) {
    return 5;
  }
  const usable = Math.max(0, width - 8);
  return Math.max(2, Math.floor((usable + gap) / (minCardWidth + gap)));
};

type ShelfSectionProps<T> = {
  shelfKey: string;
  titleText: string;
  subtitleText?: string;
  avatarUrl?: string;
  items: T[];
  layoutMode: DashboardShelfLayout;
  containerWidth: number;
  expanded: boolean;
  onToggleExpand: (shelfKey: string) => void;
  actions?: ReactNode;
  renderCard: (item: T, isCarousel: boolean) => ReactNode;
};

function ShelfSection<T>({
  shelfKey,
  titleText,
  subtitleText,
  avatarUrl,
  items,
  layoutMode,
  containerWidth,
  expanded,
  onToggleExpand,
  actions,
  renderCard,
}: ShelfSectionProps<T>) {
  const rowRef = useRef<HTMLDivElement | null>(null);
  const [canLeft, setCanLeft] = useState(false);
  const [canRight, setCanRight] = useState(false);

  const updateArrows = useCallback(() => {
    const row = rowRef.current;
    if (!row) {
      return;
    }
    setCanLeft(row.scrollLeft > 2);
    setCanRight(row.scrollLeft + row.clientWidth < row.scrollWidth - 2);
  }, []);

  useEffect(() => {
    if (layoutMode !== 'carousel') {
      return;
    }
    updateArrows();
    const row = rowRef.current;
    if (!row || typeof ResizeObserver === 'undefined') {
      return;
    }
    const ro = new ResizeObserver(updateArrows);
    ro.observe(row);
    return () => ro.disconnect();
  }, [layoutMode, items.length, containerWidth, updateArrows]);

  const scrollStep = useCallback((dir: -1 | 1) => {
    const row = rowRef.current;
    if (!row) {
      return;
    }
    const step = Math.max(240, Math.floor(row.clientWidth * 0.8));
    row.scrollBy({ left: dir * step, behavior: 'smooth' });
  }, []);

  const rowLimit = computeGridCols(containerWidth, 160, 16);
  const canExpand = layoutMode === 'grid' && items.length > rowLimit;
  const visibleItems =
    canExpand && !expanded ? items.slice(0, rowLimit) : items;

  return (
    <section className="flex w-full flex-col gap-3">
      <DashboardSectionHeader
        title={titleText}
        subtitle={subtitleText}
        avatarUrl={avatarUrl}
        actions={
          (actions || canExpand || layoutMode === 'carousel') && (
            <>
              {actions}
              {canExpand && (
                <DashboardQuietAction
                  onClick={() => onToggleExpand(shelfKey)}
                >
                  {expanded ? 'Show less' : `Show all (${items.length})`}
                </DashboardQuietAction>
              )}
              {layoutMode === 'carousel' && (
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="noShadow"
                    size="icon-sm"
                    disabled={!canLeft}
                    aria-label={`Scroll ${titleText} left`}
                    onClick={() => scrollStep(-1)}
                  >
                    <ChevronLeft size={16} />
                  </Button>
                  <Button
                    variant="noShadow"
                    size="icon-sm"
                    disabled={!canRight}
                    aria-label={`Scroll ${titleText} right`}
                    onClick={() => scrollStep(1)}
                  >
                    <ChevronRight size={16} />
                  </Button>
                </div>
              )}
            </>
          )
        }
      />

      {layoutMode === 'carousel' ? (
        <div
          ref={rowRef}
          onScroll={updateArrows}
          className="flex gap-4 overflow-x-auto pb-4"
          style={{ scrollbarWidth: 'none', msOverflowStyle: 'none' }}
        >
          {items.map((item) => renderCard(item, true))}
        </div>
      ) : (
        <CardGrid>
          {visibleItems.map((item) => renderCard(item, false))}
        </CardGrid>
      )}
    </section>
  );
}

export const PersonalizedDashboard: FC = () => {
  const navigate = useNavigate();
  const { t: tNavigation } = useTranslation('navigation');
  const openSettings = useSettingsModalStore((s) => s.open);
  const {
    totalSeconds,
    totalPlays,
    artistStats,
    trackStats,
    hourBuckets,
    activeDays,
  } = useWrappedStatsStore();
  const {
    index: playlistIndex,
    loaded: playlistsLoaded,
    loadIndex,
  } = usePlaylistStore();
  const {
    tracks: favoriteTracks,
    artists: favoriteArtists,
    loaded: favsLoaded,
    loadFromDisk,
  } = useFavoritesStore();

  const endlessRadioEnabled = useMobileEnhancementsStore(
    (s) => s.endlessRadioEnabled,
  );
  const setEndlessRadioEnabled = useMobileEnhancementsStore(
    (s) => s.setEndlessRadioEnabled,
  );
  const shelfLayout = useMobileEnhancementsStore((s) => s.dashboardShelfLayout);
  const setShelfLayout = useMobileEnhancementsStore(
    (s) => s.setDashboardShelfLayout,
  );
  const customSeedArtists = useMobileEnhancementsStore(
    (s) => s.customSeedArtists,
  );
  const setCustomSeedArtists = useMobileEnhancementsStore(
    (s) => s.setCustomSeedArtists,
  );
  const openDesktopHub = useMobileEnhancementsStore((s) => s.openDesktopHub);
  const setNowPlayingOpen = useMobileEnhancementsStore(
    (s) => s.setNowPlayingOpen,
  );
  const setNowPlayingTab = useMobileEnhancementsStore(
    (s) => s.setNowPlayingTab,
  );
  const setOfflineDrawerOpen = useMobileEnhancementsStore(
    (s) => s.setOfflineDrawerOpen,
  );

  const feed = usePersonalizedFeedStore((s) => s.feed);
  const feedLoading = usePersonalizedFeedStore((s) => s.loading);
  const refreshFeed = usePersonalizedFeedStore((s) => s.refreshFeed);
  const [historyTopTracks, setHistoryTopTracks] = useState<JumpBackItem[]>([]);
  const [historyTopArtists, setHistoryTopArtists] = useState<
    { name: string; plays: number }[]
  >([]);
  const [historyLoaded, setHistoryLoaded] = useState(false);
  const [playingArtistId, setPlayingArtistId] = useState<string | null>(null);
  const [expandedShelves, setExpandedShelves] = useState<
    Record<string, boolean>
  >({});
  const [seedInput, setSeedInput] = useState('');
  const [customizeOpen, setCustomizeOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [containerWidth, setContainerWidth] = useState(0);

  const isAndroid = isAndroidRuntime();

  const toggleShelfExpanded = useCallback((shelfKey: string) => {
    setExpandedShelves((prev) => ({
      ...prev,
      [shelfKey]: !prev[shelfKey],
    }));
  }, []);

  useEffect(() => {
    const node = containerRef.current;
    if (!node) {
      return;
    }
    const updateWidth = (next: number) => {
      if (next <= 0) {
        return;
      }
      setContainerWidth((prev) => {
        if (
          prev === 0 ||
          computeGridCols(prev, 160, 16) !== computeGridCols(next, 160, 16)
        ) {
          return next;
        }
        return prev;
      });
    };
    updateWidth(node.clientWidth);
    if (typeof ResizeObserver === 'undefined') {
      return;
    }
    const ro = new ResizeObserver((entries) => {
      updateWidth(entries[0]?.contentRect.width ?? node.clientWidth);
    });
    ro.observe(node);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (!playlistsLoaded) {
      void loadIndex();
    }
    if (!favsLoaded) {
      void loadFromDisk();
    }
  }, [playlistsLoaded, loadIndex, favsLoaded, loadFromDisk]);

  useEffect(() => {
    void refreshFeed(false);
  }, [
    refreshFeed,
    totalPlays,
    playlistsLoaded,
    favsLoaded,
    favoriteTracks.length,
    favoriteArtists.length,
    playlistIndex.length,
  ]);

  useEffect(() => {
    if (import.meta.env.MODE === 'test') {
      setHistoryLoaded(true);
      return;
    }
    let cancelled = false;
    const range = { from: 0, to: Date.now() + 86_400_000 };
    void Promise.all([
      commands.historyTopTracks(range, 8).catch(() => []),
      commands.historyTopArtists(range, 6).catch(() => []),
    ]).then(([tracks, artists]) => {
      if (cancelled) {
        return;
      }
      if (Array.isArray(tracks)) {
        setHistoryTopTracks(
          tracks.map((t, idx) => ({
            key: `hist-${idx}-${t.title}`,
            title: t.title,
            artist: (t.artists ?? []).join(', ') || 'Unknown Artist',
            coverUrl: t.artworkUrl ?? undefined,
          })),
        );
      }
      if (Array.isArray(artists)) {
        setHistoryTopArtists(
          artists.map((a) => ({ name: a.name, plays: a.plays })),
        );
      }
      setHistoryLoaded(true);
    });
    return () => {
      cancelled = true;
    };
  }, [totalPlays]);

  const persona = useMemo(
    () => computeListeningPersona(hourBuckets),
    [hourBuckets],
  );
  const streak = useMemo(
    () => computeListeningStreak(activeDays),
    [activeDays],
  );
  const minutes = Math.round(totalSeconds / 60);

  const topTracks = useMemo<JumpBackItem[]>(() => {
    const fromWrapped = Object.values(trackStats)
      .sort((a, b) => b.plays - a.plays || b.seconds - a.seconds)
      .slice(0, 8);
    return fromWrapped.length > 0 ? fromWrapped : historyTopTracks;
  }, [trackStats, historyTopTracks]);

  const mergedTopArtists = useMemo(() => {
    if (historyTopArtists.length > 0) {
      return historyTopArtists;
    }
    return Object.values(artistStats)
      .sort((a, b) => b.seconds - a.seconds || b.plays - a.plays)
      .slice(0, 6)
      .map((a) => ({ name: a.name, plays: a.plays }));
  }, [historyTopArtists, artistStats]);

  const playlists = useMemo(
    () => flattenPlaylists(playlistIndex).slice(0, 8),
    [playlistIndex],
  );

  const parsedCustomSeeds = useMemo(
    () => parseCustomSeeds(customSeedArtists),
    [customSeedArtists],
  );

  const hasSeeds =
    parsedCustomSeeds.length > 0 ||
    mergedTopArtists.length > 0 ||
    favoriteTracks.length > 0 ||
    favoriteArtists.length > 0 ||
    playlists.length > 0 ||
    historyTopTracks.length > 0 ||
    Boolean(feed && feed.seedArtists.length > 0);

  const handleSeedSubmit = (e: FormEvent) => {
    e.preventDefault();
    const added = parseCustomSeeds(seedInput);
    if (added.length === 0) {
      return;
    }
    const merged = Array.from(new Set([...parsedCustomSeeds, ...added])).join(
      ', ',
    );
    setCustomSeedArtists(merged);
    setSeedInput('');
    toast.success(`Added seed artists: ${added.join(', ')}`);
    void refreshFeed(true);
  };

  const currentHour =
    import.meta.env.MODE === 'test' ? 20 : new Date().getHours();
  const greeting = greetingForHour(currentHour);
  const seedCount = feed?.seedArtists.length ?? 0;

  const playTrackNow = (track: Track) => {
    haptic('medium');
    const q = useQueueStore.getState();
    const idx = q.items.length;
    q.addToQueue([track]);
    q.goToIndex(idx);
    playbackManager.play();
  };

  const queueSingleTrack = (track: Track) => {
    haptic('light');
    useQueueStore.getState().addToQueue([track]);
    toast.success(`Added "${track.title}" to queue`);
  };

  const playTrackList = (tracks: Track[], label: string) => {
    if (tracks.length === 0) {
      return;
    }
    haptic('medium');
    const q = useQueueStore.getState();
    q.clearQueue();
    q.addToQueue(tracks);
    playbackManager.play();
    toast.success(`Playing ${label} (${tracks.length} tracks)`);
  };

  const queueTrackList = (tracks: Track[], label: string) => {
    if (tracks.length === 0) {
      return;
    }
    haptic('light');
    useQueueStore.getState().addToQueue(tracks);
    toast.success(`Queued ${tracks.length} tracks from ${label}`);
  };

  const makeStatTrack = (t: JumpBackItem): Track => ({
    title: t.title,
    artists: [
      {
        name: t.artist,
        roles: [],
        source: { provider: 'personalized', id: t.artist },
      },
    ],
    artwork: t.coverUrl
      ? { items: [{ url: t.coverUrl, purpose: 'thumbnail' }] }
      : undefined,
    source: { provider: 'personalized', id: t.key },
  });

  const shuffleFavorites = () => {
    haptic('medium');
    if (favoriteTracks.length === 0) {
      toast.info('Heart some songs first to shuffle your favorites!');
      return;
    }
    const shuffled = favoriteTracks.map((f) => f.ref);
    for (let i = shuffled.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]];
    }
    playbackManager.playTracks(shuffled);
    toast.success(`Shuffling ${favoriteTracks.length} favorite tracks`);
  };

  const handleOpenAlbum = async (album: PersonalizedAlbumCard) => {
    haptic('medium');
    const played = await playRecommendedAlbum(album);
    if (!played) {
      void navigate({
        to: '/search',
        search: { q: `${album.artistName} ${album.title}` },
      });
    }
  };

  const handlePlaySimilarArtist = async (artist: PersonalizedArtistCard) => {
    if (playingArtistId === artist.id) {
      return;
    }
    haptic('medium');
    setPlayingArtistId(artist.id);
    try {
      const played = await playSimilarArtistMix(artist);
      if (!played) {
        void navigate({ to: '/search', search: { q: artist.name } });
      }
    } finally {
      setPlayingArtistId(null);
    }
  };

  const handleMixAction = async (
    mix: PersonalizedMixCard,
    mode: 'play' | 'save',
  ) => {
    haptic('medium');
    await playOrSaveRecommendedMix(mix, mode);
  };

  return (
    <div ref={containerRef} className="flex w-full flex-col gap-6 pb-8">
      {/* Greeting + Vibe Stats + Calm Quick Actions */}
      <Box variant="secondary" className="h-auto flex-col gap-3.5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex items-center gap-2 text-lg font-extrabold tracking-tight">
              {greeting.icon}
              <span>{greeting.text}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-xs opacity-75">
              {personaIcon(persona.title)}
              <span className="font-bold">{persona.title}</span>
              <span>· {persona.subtitle}</span>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <StatChip
              value={minutes}
              label="min"
              icon={<Headphones size={14} />}
            />
            {streak > 0 && (
              <StatChip
                value={`${streak}d`}
                label="streak"
                icon={<Flame size={14} />}
              />
            )}
            {seedCount > 0 && (
              <StatChip
                value={seedCount}
                label="seeds"
                icon={<Sparkles size={14} />}
              />
            )}
          </div>
        </div>

        {/* Primary Discovery & Hub Action Bar */}
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="default"
            size="sm"
            className="gap-2"
            onClick={() => {
              haptic('heavy');
              void spinForgottenGem();
            }}
          >
            <Dices size={14} />
            <span>Forgotten Gem</span>
          </Button>
          {favoriteTracks.length > 0 && (
            <Button
              variant="secondary"
              size="sm"
              className="gap-2"
              onClick={shuffleFavorites}
            >
              <Heart size={13} fill="currentColor" />
              <span>Shuffle Favorites ({favoriteTracks.length})</span>
            </Button>
          )}
          <Button
            variant="secondary"
            size="sm"
            className="gap-2"
            onClick={() => {
              haptic('light');
              if (isAndroid) {
                setNowPlayingTab('dsp');
                setNowPlayingOpen(true);
              } else {
                openDesktopHub('dsp');
              }
            }}
          >
            <SlidersHorizontal size={13} />
            <span>Sound Engine &amp; DSP</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            className="gap-2"
            onClick={() => {
              haptic('light');
              if (isAndroid) {
                setOfflineDrawerOpen(true);
              } else {
                openDesktopHub('wrapped');
              }
            }}
          >
            <Sparkles size={13} />
            <span>{isAndroid ? 'Downloads & Local' : 'Sonarium Hub'}</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            className="gap-2"
            onClick={() => {
              haptic('light');
              openSettings('library-health');
            }}
          >
            <Activity size={13} />
            <span>Library Health</span>
          </Button>
          {hasSeeds && (
            <Button
              variant="secondary"
              size="sm"
              disabled={feedLoading}
              className="gap-2"
              onClick={() => {
                haptic('light');
                void refreshFeed(true);
              }}
            >
              {feedLoading ? (
                <Loader2 size={13} className="animate-spin" />
              ) : (
                <RefreshCw size={13} />
              )}
              <span>{feedLoading ? 'Refreshing...' : 'Refresh'}</span>
            </Button>
          )}
          <Button
            variant={customizeOpen ? 'default' : 'tertiary'}
            size="sm"
            className="gap-1.5"
            onClick={() => {
              haptic('light');
              setCustomizeOpen((v) => !v);
            }}
          >
            <Layers size={13} />
            <span>Customize</span>
          </Button>
        </div>

        {/* Progressive-Disclosure Customize Drawer (Seeds, Layout, Endless Radio) */}
        {customizeOpen && (
          <div className="border-border surface-card flex flex-col gap-3 rounded-lg border p-3 text-xs">
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant={endlessRadioEnabled ? 'default' : 'secondary'}
                size="xs"
                className="gap-1.5"
                onClick={() => {
                  haptic('light');
                  setEndlessRadioEnabled(!endlessRadioEnabled);
                  toast.info(
                    !endlessRadioEnabled
                      ? 'Endless Vibe Radio ON'
                      : 'Endless Vibe Radio OFF',
                  );
                }}
              >
                <Radio size={12} />
                <span>
                  Endless Radio: {endlessRadioEnabled ? 'ON' : 'OFF'}
                </span>
              </Button>
              <Button
                variant="secondary"
                size="xs"
                className="gap-1.5"
                onClick={() => {
                  haptic('light');
                  setShelfLayout(shelfLayout === 'grid' ? 'carousel' : 'grid');
                }}
              >
                <Layers size={12} />
                <span>
                  Layout: {shelfLayout === 'grid' ? 'Responsive Grid' : 'Carousel'}
                </span>
              </Button>
            </div>
            <form
              onSubmit={handleSeedSubmit}
              className="flex flex-wrap items-center gap-2"
            >
              <div className="min-w-[200px] flex-1">
                <Input
                  size="sm"
                  tone="secondary"
                  value={seedInput}
                  onChange={(e) => setSeedInput(e.target.value)}
                  placeholder="Add seed artists (e.g. Duster, Current Joys, Kino)"
                />
              </div>
              <Button type="submit" size="sm" className="gap-1.5">
                <Plus size={13} />
                <span>Add Seeds</span>
              </Button>
            </form>
            {feed && feed.seedArtists.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-semibold opacity-60">Active seeds:</span>
                {feed.seedArtists.slice(0, 8).map((artist) => (
                  <Button
                    key={artist}
                    variant="tertiary"
                    size="xs"
                    onClick={() => {
                      haptic('light');
                      void navigate({ to: '/search', search: { q: artist } });
                    }}
                  >
                    {artist}
                  </Button>
                ))}
              </div>
            )}
          </div>
        )}
      </Box>

      {/* Cold-Start Empty State */}
      {!hasSeeds && !feedLoading && historyLoaded && (
        <EmptyState
          data-testid="personalized-empty-state"
          icon={<Music2 size={32} />}
          title="Start listening to build your feed"
          description="Play a few songs, favorite tracks, import a playlist, or enter favorite artists below to build your feed right away."
          action={
            <div className="flex flex-col items-center gap-3">
              <form
                onSubmit={handleSeedSubmit}
                className="flex flex-wrap items-center justify-center gap-2"
              >
                <div className="w-64 max-w-full">
                  <Input
                    size="sm"
                    tone="secondary"
                    value={seedInput}
                    onChange={(e) => setSeedInput(e.target.value)}
                    placeholder="Enter artists (e.g. Duster, Kino)"
                  />
                </div>
                <Button type="submit" size="sm" className="gap-2">
                  <Sparkles size={13} />
                  <span>Build Feed</span>
                </Button>
              </form>
              <div className="flex flex-wrap justify-center gap-2">
                <Button
                  data-testid="personalized-empty-search"
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    haptic('light');
                    void navigate({ to: '/search' });
                  }}
                >
                  Search Music
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    haptic('light');
                    void navigate({ to: '/playlists' });
                  }}
                >
                  Playlists
                </Button>
              </div>
            </div>
          }
        />
      )}

      {/* Jump Back In (Compact 4-row quick resume + shelf when expanded) */}
      {topTracks.length > 0 && (
        <JumpBackInSection
          items={topTracks}
          historyLabel={tNavigation('history')}
          onPlay={(item) => playTrackNow(makeStatTrack(item))}
          onOpenHistory={() => {
            haptic('light');
            void navigate({ to: '/history' });
          }}
        />
      )}

      {/* Your Playlists */}
      {playlists.length > 0 && (
        <ShelfSection
          shelfKey="your-playlists"
          titleText="Your Playlists"
          items={playlists}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves['your-playlists'])}
          onToggleExpand={toggleShelfExpanded}
          actions={
            <DashboardQuietAction
              data-testid="dashboard-see-all"
              onClick={() => {
                haptic('light');
                void navigate({ to: '/playlists' });
              }}
            >
              See all
            </DashboardQuietAction>
          }
          renderCard={(pl, isCarousel) => {
            const thumbs = pl.thumbnails ?? [];
            const singleThumb = thumbs[0];
            return (
              <Card
                key={pl.id}
                className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
                src={thumbs.length >= 4 ? undefined : singleThumb}
                image={
                  thumbs.length >= 4 ? (
                    <Mosaic urls={thumbs} className="h-full w-full" />
                  ) : undefined
                }
                title={pl.name}
                subtitle={`${pl.itemCount} track${pl.itemCount === 1 ? '' : 's'}`}
                onClick={() => {
                  haptic('light');
                  void navigate({
                    to: '/playlists/$playlistId',
                    params: { playlistId: pl.id },
                  });
                }}
              />
            );
          }}
        />
      )}

      {/* Your Top Artists */}
      {mergedTopArtists.length > 0 && (
        <section className="flex w-full flex-col gap-3">
          <DashboardSectionHeader title="Your Top Artists" />
          <div className="flex flex-wrap gap-2">
            {mergedTopArtists.map((a, idx) => (
              <Button
                key={`${a.name || 'artist'}-${idx}`}
                variant="secondary"
                size="sm"
                className="gap-2"
                onClick={() => {
                  haptic('light');
                  void navigate({ to: '/search', search: { q: a.name } });
                }}
              >
                <span>{a.name}</span>
                <Badge variant="pill" color="secondary">
                  {a.plays}
                </Badge>
              </Button>
            ))}
          </div>
        </section>
      )}

      {feedLoading && !feed && hasSeeds && (
        <section className="flex w-full flex-col gap-3">
          <DashboardSectionHeader title="Made for You" />
          <CardGrid.Skeleton count={4} />
        </section>
      )}

      {hasSeeds && !feed && !feedLoading && (
        <div className="border-border surface-card flex flex-wrap items-center justify-between gap-3 rounded-md border-(length:--border-width) p-4">
          <div className="min-w-0">
            <div className="text-sm font-bold">
              Recommendations are unavailable
            </div>
            <div className="text-xs opacity-60">
              Your history and playlists still work offline.
            </div>
          </div>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              haptic('light');
              void refreshFeed(true);
            }}
          >
            <RefreshCw size={13} />
            <span className="ml-2">Retry</span>
          </Button>
        </div>
      )}

      {/* Recommended for You */}
      {feed && feed.recommendedTracks.length > 0 && (
        <ShelfSection
          shelfKey="recommended-tracks"
          titleText="Recommended for You"
          subtitleText={
            feed.seedArtists.length > 0
              ? `Based on ${feed.seedArtists.slice(0, 3).join(', ')}`
              : undefined
          }
          items={feed.recommendedTracks}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves['recommended-tracks'])}
          onToggleExpand={toggleShelfExpanded}
          actions={
            <>
              <Button
                variant="default"
                size="xs"
                className="gap-1"
                onClick={() =>
                  playTrackList(
                    feed.recommendedTracks.map((item) => item.track),
                    'Made for You',
                  )
                }
              >
                <Play size={12} fill="currentColor" />
                <span>Play Mix</span>
              </Button>
              <Button
                variant="secondary"
                size="xs"
                className="gap-1"
                onClick={() =>
                  queueTrackList(
                    feed.recommendedTracks.map((item) => item.track),
                    'Made for You',
                  )
                }
              >
                <Plus size={12} />
                <span>Queue All</span>
              </Button>
            </>
          }
          renderCard={(item, isCarousel) => {
            const coverUrl =
              pickArtwork(item.track.artwork, 'cover', 300)?.url ??
              pickArtwork(item.track.artwork, 'thumbnail', 180)?.url ??
              pickArtwork(item.track.album?.artwork, 'cover', 300)?.url ??
              pickArtwork(item.track.album?.artwork, 'thumbnail', 180)?.url;
            const artistLabel =
              item.track.artists?.map((a) => a.name).join(', ') ||
              'Unknown Artist';
            return (
              <Card
                key={`${item.track.source.provider}-${item.track.source.id}`}
                className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
                src={coverUrl}
                title={item.track.title}
                subtitle={`${artistLabel} - ${item.reason}`}
                onClick={() => playTrackNow(item.track)}
                onPlay={() => playTrackNow(item.track)}
                labels={{ play: 'Play', menu: 'Track actions' }}
                menuItems={
                  <Popover.Item
                    icon={<Plus size={14} />}
                    onClick={() => queueSingleTrack(item.track)}
                  >
                    Add to Queue
                  </Popover.Item>
                }
              />
            );
          }}
        />
      )}

      {/* Because You Listen to <Artist> */}
      {feed?.artistShelves.map((shelf) => (
        <ShelfSection
          key={shelf.seedArtist}
          shelfKey={`shelf:${shelf.seedArtist}`}
          titleText={`Because You Listen to ${shelf.seedArtist}`}
          avatarUrl={shelf.seedImageUrl}
          items={shelf.tracks}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves[`shelf:${shelf.seedArtist}`])}
          onToggleExpand={toggleShelfExpanded}
          actions={
            <Button
              variant="secondary"
              size="xs"
              className="gap-1"
              onClick={() =>
                playTrackList(shelf.tracks, `${shelf.seedArtist} Radio`)
              }
            >
              <Play size={12} fill="currentColor" />
              <span>Play Radio</span>
            </Button>
          }
          renderCard={(track, isCarousel) => {
            const coverUrl =
              pickArtwork(track.artwork, 'cover', 300)?.url ??
              pickArtwork(track.artwork, 'thumbnail', 180)?.url ??
              pickArtwork(track.album?.artwork, 'cover', 300)?.url ??
              pickArtwork(track.album?.artwork, 'thumbnail', 180)?.url;
            const artistLabel =
              track.artists?.map((a) => a.name).join(', ') || 'Unknown Artist';
            return (
              <Card
                key={`${shelf.seedArtist}-${track.source.id}`}
                className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
                src={coverUrl}
                title={track.title}
                subtitle={artistLabel}
                onClick={() => playTrackNow(track)}
                onPlay={() => playTrackNow(track)}
                labels={{ play: 'Play', menu: 'Track actions' }}
                menuItems={
                  <Popover.Item
                    icon={<Plus size={14} />}
                    onClick={() => queueSingleTrack(track)}
                  >
                    Add to Queue
                  </Popover.Item>
                }
              />
            );
          }}
        />
      ))}

      {/* Similar Artists */}
      {feed && feed.similarArtists.length > 0 && (
        <ShelfSection
          shelfKey="similar-artists"
          titleText="Similar Artists"
          items={feed.similarArtists}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves['similar-artists'])}
          onToggleExpand={toggleShelfExpanded}
          renderCard={(artist, isCarousel) => (
            <Card
              key={artist.id}
              className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
              src={artist.imageUrl}
              title={artist.name}
              subtitle={artist.reason}
              isLoading={playingArtistId === artist.id}
              onClick={() => {
                haptic('light');
                void navigate({ to: '/search', search: { q: artist.name } });
              }}
              onPlay={() => void handlePlaySimilarArtist(artist)}
              labels={{
                play: `Play ${artist.name}`,
                menu: 'Artist actions',
              }}
              menuItems={
                <Popover.Item
                  icon={<ArrowRight size={14} />}
                  onClick={() => {
                    haptic('light');
                    void navigate({
                      to: '/search',
                      search: { q: artist.name },
                    });
                  }}
                >
                  Search Artist
                </Popover.Item>
              }
            />
          )}
        />
      )}

      {/* New Releases & Albums */}
      {feed && feed.albums.length > 0 && (
        <ShelfSection
          shelfKey="albums"
          titleText="Albums & Releases"
          items={feed.albums}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves['albums'])}
          onToggleExpand={toggleShelfExpanded}
          renderCard={(album, isCarousel) => {
            const releaseYear = album.releaseDate?.slice(0, 4);
            const subtitle = releaseYear
              ? `${album.artistName} (${releaseYear})`
              : album.artistName;
            return (
              <Card
                key={`${album.id}-${album.title}`}
                className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
                src={album.coverUrl}
                title={album.title}
                subtitle={subtitle}
                onClick={() => void handleOpenAlbum(album)}
                onPlay={() => void handleOpenAlbum(album)}
                labels={{ play: 'Play album' }}
              />
            );
          }}
        />
      )}

      {/* Mixes for You */}
      {feed && feed.mixes.length > 0 && (
        <ShelfSection
          shelfKey="mixes"
          titleText="Mixes for You"
          items={feed.mixes}
          layoutMode={shelfLayout}
          containerWidth={containerWidth}
          expanded={Boolean(expandedShelves['mixes'])}
          onToggleExpand={toggleShelfExpanded}
          renderCard={(mix, isCarousel) => (
            <Card
              key={mix.id}
              className={isCarousel ? 'w-42 shrink-0' : 'w-full'}
              src={mix.pictureUrl}
              title={mix.title}
              subtitle={`${mix.trackCount} tracks · ${mix.seedArtist}`}
              onClick={() => void handleMixAction(mix, 'play')}
              onPlay={() => void handleMixAction(mix, 'play')}
              labels={{ play: 'Play mix', menu: 'Mix actions' }}
              menuItems={
                <Popover.Item
                  icon={<Bookmark size={14} />}
                  onClick={() => void handleMixAction(mix, 'save')}
                >
                  Save to Playlists
                </Popover.Item>
              }
            />
          )}
        />
      )}
    </div>
  );
};
