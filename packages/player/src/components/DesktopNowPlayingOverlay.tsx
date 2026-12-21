import {
  ArrowLeftRight,
  Bookmark,
  Check,
  ChevronDown,
  Dices,
  Disc,
  Download,
  Heart,
  Loader2,
  MicVocal,
  Moon,
  Music2,
  Pause,
  Play,
  RefreshCw,
  Repeat,
  Repeat1,
  Share2,
  Shuffle,
  SkipBack,
  SkipForward,
  Sparkles,
  Trash2,
  Zap,
} from 'lucide-react';
import { FC, useCallback, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';
import { pickArtwork, type RepeatMode } from '@nuclearplayer/model';
import { MarqueeText } from '@nuclearplayer/ui';

import { useCoreSetting } from '../hooks/useCoreSetting';
import { useCurrentQueueItem } from '../hooks/useCurrentQueueItem';
import { useQueue } from '../hooks/useQueue';
import { useTrackActions } from '../hooks/useTrackActions';
import { spinForgottenGem } from '../services/endlessRadio';
import {
  shuffleRemainingQueue,
  useMobileEnhancementsStore,
} from '../services/mobileEnhancements';
import { playbackManager } from '../services/playback';
import { shareTrack } from '../services/shareService';
import { resolveAllProviderCandidates } from '../services/streamingHost';
import { isOfflineBypassed } from '../services/streamResolution/offlineBypass';
import { shareTrackVibeCard } from '../services/vibeCardGenerator';
import { useCustomWallpaperStore } from '../stores/customWallpaperStore';
import { getTrackDownloadKey, useDownloadStore } from '../stores/downloadStore';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import { AudioDspPanel } from './AudioDspPanel';
import { BeatVisualizer } from './BeatVisualizer';
import { ClearQueueDialog } from './ClearQueueDialog';
import { ConnectedStreamVerification } from './ConnectedStreamVerification';
import { RemoveDownloadDialog } from './RemoveDownloadDialog';

const formatSeconds = (sec: number): string => {
  if (!Number.isFinite(sec) || sec < 0) {
    return '0:00';
  }
  const total = Math.floor(sec);
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
};

export const DesktopNowPlayingOverlay: FC = () => {
  const { t: tLyrics } = useTranslation('lyrics');
  const currentItem = useCurrentQueueItem();
  const { items: queueItems, currentIndex } = useQueue();
  const goToNext = useQueueStore((s) => s.goToNext);
  const goToPrevious = useQueueStore((s) => s.goToPrevious);
  const goToId = useQueueStore((s) => s.goToId);
  const clearQueue = useQueueStore((s) => s.clearQueue);

  const { status, seek: position, duration } = useSoundStore();
  const isPlaying = status === 'playing';

  const [shuffleEnabled, setShuffleEnabled] =
    useCoreSetting<boolean>('playback.shuffle');
  const [repeatMode, setRepeatMode] =
    useCoreSetting<RepeatMode>('playback.repeat');
  const trackActions = useTrackActions();
  const customWallpaper = useCustomWallpaperStore();
  const downloadedItems = useDownloadStore((s) => s.items);
  const downloadingKeys = useDownloadStore((s) => s.downloadingKeys);
  const downloadTrack = useDownloadStore((s) => s.downloadTrack);
  const downloadTracks = useDownloadStore((s) => s.downloadTracks);
  const removeDownload = useDownloadStore((s) => s.removeDownload);

  const {
    nowPlayingOpen,
    nowPlayingTab,
    desktopStreamPickerOpen,
    sleepEndAt,
    oledBlackMode,
    sponsorBlockEnabled,
    playbackSpeed,
    preservePitch,
    dominantColor,
    syncedLyrics,
    plainLyrics,
    lyricsLoading,
    preResolvedIds,
    loopA,
    loopB,
    trackBookmarks,
    visualizerEnabled,
    karaokeEnabled,
    setNowPlayingOpen,
    setNowPlayingTab,
    setDesktopStreamPickerOpen,
    cycleSleepTimer,
    setLoopA,
    setLoopB,
    clearLoop,
    setTrackBookmark,
    setKaraokeEnabled,
  } = useMobileEnhancementsStore();

  const [searchingAllStreams, setSearchingAllStreams] = useState(false);
  const [clearQueueDialogOpen, setClearQueueDialogOpen] = useState(false);
  const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
  const [vinylMode, setVinylMode] = useState(false);
  const [heartBurstKey, setHeartBurstKey] = useState(0);
  const [scrubTime, setScrubTime] = useState<number | null>(null);
  const [sleepRemainingMin, setSleepRemainingMin] = useState<number | null>(
    null,
  );
  const activeLyricRef = useRef<HTMLButtonElement | null>(null);
  const lastArtClickRef = useRef<number>(0);
  const autoSearchedStreamItemRef = useRef<string | null>(null);
  const pendingScrubRef = useRef<number | null>(null);

  const commitSeekScrub = useCallback(() => {
    const target = pendingScrubRef.current;
    if (target === null) {
      return;
    }
    pendingScrubRef.current = null;
    setScrubTime(null);
    useSoundStore.getState().seekTo(target);
  }, []);

  useEffect(() => {
    pendingScrubRef.current = null;
    setScrubTime(null);
  }, [currentItem?.id]);

  const track = currentItem?.track;
  const coverUrl = track
    ? (pickArtwork(track.artwork, 'thumbnail', 512)?.url ??
      pickArtwork(track.album?.artwork, 'thumbnail', 512)?.url)
    : undefined;
  const artistName =
    track?.artists?.map((a) => a.name).join(', ') || 'Unknown Artist';
  const dlKey = track ? getTrackDownloadKey(track) : '';
  const isTrackDownloaded = Boolean(dlKey && downloadedItems[dlKey]);
  const isTrackDownloading = Boolean(dlKey && downloadingKeys[dlKey]);
  const isTrackFavorite = track ? trackActions.isFavorite(track) : false;

  const nextItem = queueItems[currentIndex + 1];
  const isNextPreResolved = Boolean(
    nextItem &&
    (preResolvedIds[nextItem.id] ||
      downloadedItems[getTrackDownloadKey(nextItem.track)]),
  );

  useEffect(() => {
    if (!sleepEndAt) {
      setSleepRemainingMin(null);
      return;
    }
    const updateRem = () => {
      const leftMs = sleepEndAt - Date.now();
      setSleepRemainingMin(
        leftMs > 0 ? Math.max(1, Math.ceil(leftMs / 60_000)) : null,
      );
    };
    updateRem();
    const id = window.setInterval(updateRem, 10_000);
    return () => window.clearInterval(id);
  }, [sleepEndAt]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') {
        return;
      }
      if (desktopStreamPickerOpen) {
        setDesktopStreamPickerOpen(false);
      } else if (nowPlayingOpen) {
        setNowPlayingOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    desktopStreamPickerOpen,
    nowPlayingOpen,
    setDesktopStreamPickerOpen,
    setNowPlayingOpen,
  ]);

  let activeLyricIndex = -1;
  for (let i = 0; i < syncedLyrics.length; i++) {
    if (position >= syncedLyrics[i].timeSec) {
      activeLyricIndex = i;
    } else {
      break;
    }
  }

  useEffect(() => {
    if (nowPlayingOpen && nowPlayingTab === 'lyrics' && activeLyricIndex >= 0) {
      activeLyricRef.current?.scrollIntoView({
        behavior: 'smooth',
        block: 'center',
      });
    }
  }, [activeLyricIndex, nowPlayingOpen, nowPlayingTab]);

  const handleSearchAllStreams = async (silentEmpty = false) => {
    if (!track || !currentItem || searchingAllStreams) {
      return;
    }
    setSearchingAllStreams(true);
    try {
      const all = await resolveAllProviderCandidates(track);
      if (all.length === 0) {
        if (!silentEmpty) {
          toast.info('No additional streams found across sources');
        }
      } else {
        const existing = track.streamCandidates ?? [];
        const seen = new Set(
          existing.map((c) => `${c.source?.provider ?? 'default'}:${c.id}`),
        );
        const extras = all.filter(
          (c) => !seen.has(`${c.source?.provider ?? 'default'}:${c.id}`),
        );
        const combined = [...existing, ...extras];
        useQueueStore.getState().updateItemState(currentItem.id, {
          track: { ...track, streamCandidates: combined },
        });
        if (!silentEmpty) {
          toast.success(
            `Found ${combined.length} stream${combined.length === 1 ? '' : 's'} across sources`,
          );
        }
      }
    } finally {
      setSearchingAllStreams(false);
    }
  };

  useEffect(() => {
    if (
      desktopStreamPickerOpen &&
      currentItem &&
      track &&
      (track.streamCandidates?.length ?? 0) <= 1 &&
      !searchingAllStreams &&
      autoSearchedStreamItemRef.current !== currentItem.id
    ) {
      autoSearchedStreamItemRef.current = currentItem.id;
      void handleSearchAllStreams(true);
    }
  }, [desktopStreamPickerOpen, currentItem?.id]);

  const handleArtDoubleClick = () => {
    const now = Date.now();
    if (now - lastArtClickRef.current < 320 && track) {
      lastArtClickRef.current = 0;
      if (!isTrackFavorite) {
        trackActions.toggleFavorite(track);
      }
      setHeartBurstKey((k) => k + 1);
    } else {
      lastArtClickRef.current = now;
    }
  };

  const handleToggleRepeat = () => {
    const modes: RepeatMode[] = ['off', 'all', 'one'];
    const idx = modes.indexOf(repeatMode ?? 'off');
    setRepeatMode(modes[(idx + 1) % modes.length]);
  };

  return (
    <>
      {/* Desktop Immersive Expanded Now Playing Overlay */}
      {nowPlayingOpen && (
        <div
          data-testid="desktop-now-playing-overlay"
          className="fixed inset-0 z-50 flex flex-col overflow-hidden"
          style={
            customWallpaper.enabled && customWallpaper.imageDataUrl
              ? {
                  backgroundImage: `linear-gradient(rgba(0, 0, 0, ${Math.max(0.35, customWallpaper.dim)}), rgba(0, 0, 0, ${Math.max(0.5, customWallpaper.dim)})), url("${customWallpaper.imageDataUrl.replace(/["\\\r\n]/g, '')}")`,
                  backgroundSize: 'cover',
                  backgroundPosition: 'center',
                  backgroundColor: '#000000',
                  color: '#ffffff',
                }
              : {
                  backgroundImage: oledBlackMode
                    ? `radial-gradient(circle at 50% 18%, ${dominantColor}44 0%, #000000 70%)`
                    : `radial-gradient(circle at 50% 18%, ${dominantColor}66 0%, var(--background) 75%)`,
                  backgroundColor: oledBlackMode
                    ? '#000000'
                    : 'var(--background)',
                  color: oledBlackMode ? '#ffffff' : 'var(--foreground)',
                }
          }
        >
          <div className="mx-auto flex w-full max-w-4xl items-center justify-between px-6 py-4">
            <button
              type="button"
              className="flex size-9 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
              onClick={() => setNowPlayingOpen(false)}
              aria-label="Close Expanded Player"
            >
              <ChevronDown size={20} />
            </button>

            <div className="flex items-center gap-1 rounded-full bg-black/25 p-1 text-xs font-bold">
              {(
                [
                  ['player', 'Player'],
                  ['lyrics', 'Lyrics'],
                  ['dsp', 'EQ / DSP'],
                  ['queue', `Queue (${queueItems.length})`],
                ] as const
              ).map(([tabKey, label]) => (
                <button
                  key={tabKey}
                  type="button"
                  className={`rounded-full px-3.5 py-1 transition ${
                    nowPlayingTab === tabKey
                      ? 'bg-primary text-primary-foreground shadow'
                      : 'opacity-75 hover:opacity-100'
                  }`}
                  onClick={() => setNowPlayingTab(tabKey)}
                >
                  {label}
                </button>
              ))}
            </div>

            <button
              type="button"
              className={`flex h-9 items-center justify-center gap-1 rounded-full px-3 text-xs font-bold ${
                sleepRemainingMin
                  ? 'bg-primary text-primary-foreground shadow'
                  : 'bg-black/25 hover:bg-black/40'
              }`}
              onClick={cycleSleepTimer}
              aria-label="Sleep Timer"
            >
              <Moon size={15} />
              {sleepRemainingMin ? <span>{sleepRemainingMin}m</span> : null}
            </button>
          </div>

          <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col overflow-hidden px-6 pb-6">
            {nowPlayingTab === 'player' && (
              <div className="flex flex-1 flex-col justify-between overflow-y-auto py-2">
                <div className="my-auto flex flex-col items-center">
                  <div className="relative">
                    <div
                      onClick={handleArtDoubleClick}
                      className={`border-border relative aspect-square w-64 cursor-pointer overflow-hidden border-2 shadow-2xl transition-all duration-300 ${
                        vinylMode ? 'rounded-full' : 'rounded-2xl'
                      } ${isPlaying ? 'scale-100' : 'scale-[0.94] opacity-90'}`}
                      style={{
                        boxShadow: `0 18px 50px -12px ${dominantColor}88`,
                      }}
                    >
                      <div
                        className={`size-full ${vinylMode ? 'nuclear-vinyl-spin' : ''}`}
                        style={
                          vinylMode
                            ? {
                                animationPlayState: isPlaying
                                  ? 'running'
                                  : 'paused',
                              }
                            : undefined
                        }
                      >
                        {coverUrl ? (
                          <img
                            src={coverUrl}
                            alt=""
                            className="size-full object-cover"
                          />
                        ) : (
                          <div className="bg-muted flex size-full items-center justify-center">
                            <Music2 size={64} className="opacity-40" />
                          </div>
                        )}
                      </div>
                      {vinylMode && (
                        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                          <div className="size-11 rounded-full border-4 border-black/60 bg-black/80 shadow-inner" />
                        </div>
                      )}
                      {heartBurstKey > 0 && (
                        <div
                          key={heartBurstKey}
                          className="nuclear-heart-burst pointer-events-none absolute inset-0 flex items-center justify-center"
                        >
                          <Heart
                            size={76}
                            fill="#f43f5e"
                            className="text-rose-500 drop-shadow-lg"
                          />
                        </div>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => setVinylMode((v) => !v)}
                      className={`absolute -end-2 -bottom-2 flex size-9 items-center justify-center rounded-full border border-white/20 shadow-lg backdrop-blur-md transition ${
                        vinylMode
                          ? 'bg-primary text-primary-foreground'
                          : 'bg-black/55 text-white'
                      }`}
                      title={
                        vinylMode
                          ? 'Switch to Cover Art'
                          : 'Spinning Vinyl Mode'
                      }
                      aria-label="Toggle Vinyl Mode"
                    >
                      <Disc
                        size={17}
                        className={vinylMode && isPlaying ? 'animate-spin' : ''}
                      />
                    </button>
                  </div>

                  {visualizerEnabled && (
                    <BeatVisualizer playing={isPlaying} color={dominantColor} />
                  )}

                  <div className="mt-3 flex flex-wrap items-center justify-center gap-1.5 text-[11px] font-bold">
                    {track && currentItem && (
                      <button
                        type="button"
                        onClick={() => setDesktopStreamPickerOpen(true)}
                        className="rounded-full border border-white/20 bg-black/35 px-3 py-0.5 text-white hover:bg-black/55"
                      >
                        🔀 Switch Stream (
                        {isTrackDownloaded &&
                        !isOfflineBypassed(currentItem.id) &&
                        (track.streamCandidates?.length ?? 0) === 0
                          ? 'Offline'
                          : (track.streamCandidates?.length ?? 0)}
                        )
                      </button>
                    )}
                    {isTrackDownloaded && (
                      <span className="rounded-full bg-emerald-500/25 px-2.5 py-0.5 text-emerald-300">
                        ✓ Offline Ready
                      </span>
                    )}
                    {sponsorBlockEnabled && (
                      <span className="rounded-full bg-amber-500/25 px-2.5 py-0.5 text-amber-300">
                        ⚡ SponsorBlock
                      </span>
                    )}
                    {isNextPreResolved && (
                      <span className="rounded-full bg-cyan-500/25 px-2.5 py-0.5 text-cyan-300">
                        🚀 Next Track Pre-Resolved
                      </span>
                    )}
                    {playbackSpeed !== 1 && (
                      <span className="rounded-full bg-purple-500/25 px-2.5 py-0.5 text-purple-300">
                        {playbackSpeed}x {!preservePitch ? '(Pitch Shift)' : ''}
                      </span>
                    )}
                  </div>
                </div>

                <div className="mt-4 space-y-4">
                  <div className="flex items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <MarqueeText
                        as="h2"
                        className="text-2xl font-extrabold"
                        data-testid="desktop-now-playing-title"
                      >
                        {track?.title ?? 'No Track Playing'}
                      </MarqueeText>
                      <p className="truncate text-sm opacity-75">
                        {artistName}
                      </p>
                    </div>

                    {track && (
                      <div className="flex shrink-0 items-center gap-1.5">
                        <button
                          type="button"
                          className="flex size-9 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                          onClick={() => void shareTrack(track)}
                          aria-label="Share Song"
                          title="Share Song Link"
                        >
                          <Share2 size={17} />
                        </button>
                        <button
                          type="button"
                          className="flex size-9 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                          onClick={() =>
                            void shareTrackVibeCard({
                              title: track.title,
                              artist: artistName,
                              coverUrl,
                              dominantColor,
                              lyricLine:
                                activeLyricIndex >= 0
                                  ? syncedLyrics[activeLyricIndex]?.text
                                  : undefined,
                            })
                          }
                          aria-label="Share Vibe Card"
                          title="Download Track Vibe Card"
                        >
                          <Sparkles size={16} />
                        </button>
                        <button
                          type="button"
                          className="flex size-9 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                          onClick={() => {
                            trackActions.toggleFavorite(track);
                            if (!isTrackFavorite) {
                              setHeartBurstKey((k) => k + 1);
                            }
                          }}
                          aria-label="Favorite"
                        >
                          <Heart
                            size={18}
                            fill={isTrackFavorite ? 'currentColor' : 'none'}
                            className={isTrackFavorite ? 'text-rose-500' : ''}
                          />
                        </button>
                        <button
                          type="button"
                          className="flex size-9 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                          onClick={() => {
                            if (isTrackDownloading) {
                              return;
                            }
                            if (isTrackDownloaded) {
                              setRemoveDialogOpen(true);
                            } else {
                              void downloadTrack(track);
                            }
                          }}
                          aria-label="Download"
                        >
                          {isTrackDownloading ? (
                            <Loader2 size={18} className="animate-spin" />
                          ) : isTrackDownloaded ? (
                            <Check size={18} className="text-emerald-400" />
                          ) : (
                            <Download size={18} />
                          )}
                        </button>
                      </div>
                    )}
                  </div>

                  <div className="space-y-1.5">
                    <input
                      type="range"
                      min={0}
                      max={duration > 0 ? duration : 100}
                      step={0.5}
                      value={scrubTime ?? position}
                      onChange={(e) => {
                        const val = Number(e.target.value);
                        pendingScrubRef.current = val;
                        setScrubTime(val);
                      }}
                      onPointerUp={commitSeekScrub}
                      onPointerCancel={commitSeekScrub}
                      onMouseUp={commitSeekScrub}
                      onTouchEnd={commitSeekScrub}
                      onTouchCancel={commitSeekScrub}
                      onKeyUp={commitSeekScrub}
                      onBlur={commitSeekScrub}
                      className="accent-primary h-1.5 w-full cursor-pointer rounded-lg"
                    />
                    <div className="flex justify-between font-mono text-[11px] opacity-75">
                      <span>{formatSeconds(scrubTime ?? position)}</span>
                      <span>{formatSeconds(duration)}</span>
                    </div>

                    {track && (
                      <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-[11px] font-bold">
                        <div className="flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => {
                              setLoopA(position);
                              toast.info(
                                `Loop A set at ${formatSeconds(position)}`,
                              );
                            }}
                            className={`rounded-full px-2.5 py-1 ${
                              loopA !== null
                                ? 'bg-primary text-primary-foreground'
                                : 'bg-black/25 opacity-80'
                            }`}
                          >
                            A{loopA !== null ? ` ${formatSeconds(loopA)}` : ''}
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              if (loopA === null) {
                                toast.info('Set point A first');
                                return;
                              }
                              if (position <= loopA + 0.5) {
                                toast.info('Point B must be after point A');
                                return;
                              }
                              setLoopB(position);
                              toast.info(
                                `🔁 Looping ${formatSeconds(loopA)} → ${formatSeconds(position)}`,
                              );
                            }}
                            className={`rounded-full px-2.5 py-1 ${
                              loopB !== null
                                ? 'bg-primary text-primary-foreground animate-pulse'
                                : 'bg-black/25 opacity-80'
                            }`}
                          >
                            B{loopB !== null ? ` ${formatSeconds(loopB)}` : ''}
                          </button>
                          {(loopA !== null || loopB !== null) && (
                            <button
                              type="button"
                              onClick={clearLoop}
                              className="rounded-full bg-black/25 px-2 py-1 opacity-75"
                              title="Clear A-B Loop"
                            >
                              ×
                            </button>
                          )}
                        </div>

                        {(() => {
                          const savedDrop = dlKey
                            ? trackBookmarks[dlKey]
                            : undefined;
                          return (
                            <div className="flex items-center gap-1">
                              {savedDrop !== undefined ? (
                                <>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      useSoundStore
                                        .getState()
                                        .seekTo(savedDrop);
                                      playbackManager.play();
                                    }}
                                    className="flex items-center gap-1 rounded-full bg-amber-500/25 px-2.5 py-1 text-amber-300"
                                  >
                                    <Bookmark size={11} fill="currentColor" />
                                    <span>Drop {formatSeconds(savedDrop)}</span>
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      if (dlKey) {
                                        setTrackBookmark(dlKey, null);
                                      }
                                    }}
                                    className="rounded-full bg-black/25 px-2 py-1 opacity-70"
                                    title="Clear Drop Bookmark"
                                  >
                                    ×
                                  </button>
                                </>
                              ) : (
                                <button
                                  type="button"
                                  onClick={() => {
                                    if (dlKey) {
                                      setTrackBookmark(dlKey, position);
                                      toast.success(
                                        `🔖 Saved Drop bookmark at ${formatSeconds(position)}`,
                                      );
                                    }
                                  }}
                                  className="flex items-center gap-1 rounded-full bg-black/25 px-2.5 py-1 opacity-80"
                                >
                                  <Bookmark size={11} />
                                  <span>Mark Drop</span>
                                </button>
                              )}
                            </div>
                          );
                        })()}
                      </div>
                    )}
                  </div>

                  <div className="flex items-center justify-center gap-6 pb-2">
                    <button
                      type="button"
                      className={`flex size-10 items-center justify-center rounded-full ${
                        shuffleEnabled
                          ? 'bg-primary text-primary-foreground'
                          : 'bg-black/20 opacity-75'
                      }`}
                      onClick={() => setShuffleEnabled(!shuffleEnabled)}
                      aria-label="Shuffle"
                    >
                      <Shuffle size={18} />
                    </button>
                    <button
                      type="button"
                      className="flex size-12 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                      onClick={() => {
                        if (position > 3) {
                          useSoundStore.getState().seekTo(0);
                        } else {
                          goToPrevious();
                        }
                      }}
                      aria-label="Previous"
                    >
                      <SkipBack size={22} />
                    </button>
                    <button
                      type="button"
                      className="bg-primary text-primary-foreground flex size-14 items-center justify-center rounded-full shadow-xl"
                      onClick={playbackManager.toggle}
                      aria-label="Play/Pause"
                    >
                      {isPlaying ? <Pause size={26} /> : <Play size={26} />}
                    </button>
                    <button
                      type="button"
                      className="flex size-12 items-center justify-center rounded-full bg-black/25 hover:bg-black/40"
                      onClick={goToNext}
                      aria-label="Next"
                    >
                      <SkipForward size={22} />
                    </button>
                    <button
                      type="button"
                      className={`flex size-10 items-center justify-center rounded-full ${
                        repeatMode && repeatMode !== 'off'
                          ? 'bg-primary text-primary-foreground'
                          : 'bg-black/20 opacity-75'
                      }`}
                      onClick={handleToggleRepeat}
                      aria-label="Repeat"
                    >
                      {repeatMode === 'one' ? (
                        <Repeat1 size={18} />
                      ) : (
                        <Repeat size={18} />
                      )}
                    </button>
                  </div>
                </div>
              </div>
            )}

            {nowPlayingTab === 'lyrics' && (
              <div className="flex-1 overflow-y-auto py-3">
                <div className="mb-3 flex items-center justify-between gap-2">
                  <span className="text-xs opacity-65">
                    {tLyrics('tapLineToSeek')}
                  </span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => {
                        const nextEnabled = !karaokeEnabled;
                        setKaraokeEnabled(nextEnabled);
                        toast.info(
                          nextEnabled
                            ? tLyrics('karaoke.onToast')
                            : tLyrics('karaoke.offToast'),
                        );
                      }}
                      className={`flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-bold ${
                        karaokeEnabled
                          ? 'bg-primary text-primary-foreground shadow'
                          : 'bg-black/25 opacity-85'
                      }`}
                    >
                      <MicVocal size={13} />
                      <span>
                        {karaokeEnabled
                          ? tLyrics('karaoke.on')
                          : tLyrics('karaoke.mode')}
                      </span>
                    </button>
                  </div>
                </div>
                {lyricsLoading ? (
                  <div className="flex h-full flex-col items-center justify-center gap-2 opacity-75">
                    <Loader2 size={28} className="animate-spin" />
                    <span className="text-sm">{tLyrics('fetchingSynced')}</span>
                  </div>
                ) : syncedLyrics.length > 0 ? (
                  <div className="space-y-2.5 py-4">
                    {syncedLyrics.map((line, idx) => {
                      const isActive = idx === activeLyricIndex;
                      return (
                        <button
                          key={`${line.timeSec}-${idx}`}
                          type="button"
                          ref={isActive ? activeLyricRef : undefined}
                          onClick={() => {
                            useSoundStore.getState().seekTo(line.timeSec);
                            playbackManager.play();
                          }}
                          className={`block w-full rounded-lg px-3 py-2 text-left transition-all ${
                            isActive
                              ? 'bg-primary/25 text-lg font-extrabold'
                              : 'text-sm opacity-60 hover:opacity-90'
                          }`}
                        >
                          <span className="me-2 font-mono text-[10px] opacity-60">
                            {formatSeconds(line.timeSec)}
                          </span>
                          <span>{line.text}</span>
                          {isActive && track && (
                            <span
                              role="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void shareTrackVibeCard({
                                  title: track.title,
                                  artist: artistName,
                                  coverUrl,
                                  dominantColor,
                                  lyricLine: line.text,
                                });
                              }}
                              className="ms-2 inline-flex items-center gap-1 rounded-full bg-white/15 px-2 py-0.5 align-middle text-[10px] font-bold"
                            >
                              <Share2 size={10} /> Card
                            </span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                ) : plainLyrics ? (
                  <pre className="font-sans text-sm leading-relaxed whitespace-pre-wrap opacity-90">
                    {plainLyrics}
                  </pre>
                ) : (
                  <div className="flex h-full flex-col items-center justify-center text-center opacity-70">
                    <MicVocal size={42} className="mb-2 opacity-50" />
                    <p className="text-sm font-bold">
                      {tLyrics('noSyncedLyrics')}
                    </p>
                  </div>
                )}
              </div>
            )}

            {nowPlayingTab === 'dsp' && (
              <div className="flex-1 overflow-y-auto py-3">
                <AudioDspPanel showMobileOnlyControls={false} />
              </div>
            )}

            {nowPlayingTab === 'queue' && (
              <div className="flex flex-1 flex-col overflow-hidden py-2">
                <div className="mb-3 flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    className="flex items-center gap-1 rounded-lg bg-black/25 px-3 py-1.5 text-xs font-bold hover:bg-black/40"
                    onClick={shuffleRemainingQueue}
                  >
                    <Shuffle size={13} /> Shuffle Upcoming
                  </button>
                  <button
                    type="button"
                    className="flex items-center gap-1 rounded-lg bg-black/25 px-3 py-1.5 text-xs font-bold hover:bg-black/40"
                    onClick={() => void spinForgottenGem()}
                  >
                    <Dices size={13} /> Forgotten Gem
                  </button>
                  <button
                    type="button"
                    className="flex items-center gap-1 rounded-lg bg-black/25 px-3 py-1.5 text-xs font-bold hover:bg-black/40"
                    onClick={() =>
                      void downloadTracks(queueItems.map((i) => i.track))
                    }
                  >
                    <Download size={13} /> Save All ({queueItems.length})
                  </button>
                  <button
                    type="button"
                    className="flex items-center gap-1 rounded-lg bg-black/25 px-3 py-1.5 text-xs font-bold hover:bg-black/40"
                    onClick={() => setClearQueueDialogOpen(true)}
                    aria-label="Clear Queue"
                  >
                    <Trash2 size={13} />
                  </button>
                </div>

                <div className="flex-1 space-y-1.5 overflow-y-auto">
                  {queueItems.map((item, idx) => {
                    const isCurrent = idx === currentIndex;
                    const key = getTrackDownloadKey(item.track);
                    const isDl = Boolean(downloadedItems[key]);
                    const isPre = Boolean(preResolvedIds[item.id]);
                    return (
                      <div
                        key={item.id}
                        onClick={() => {
                          goToId(item.id);
                          playbackManager.play();
                        }}
                        className={`flex cursor-pointer items-center justify-between rounded-lg px-3 py-2 ${
                          isCurrent
                            ? 'bg-primary text-primary-foreground font-bold'
                            : 'bg-black/20 hover:bg-black/30'
                        }`}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-bold">
                            {idx + 1}. {item.track.title}
                          </div>
                          <div className="truncate text-[11px] opacity-75">
                            {item.track.artists?.map((a) => a.name).join(', ')}
                          </div>
                        </div>
                        <div className="ms-2 flex items-center gap-1 text-[10px]">
                          {isDl && (
                            <span className="rounded bg-emerald-500/30 px-1.5 py-0.5 text-emerald-300">
                              ✓ Offline
                            </span>
                          )}
                          {!isDl && isPre && (
                            <span className="rounded bg-amber-500/30 px-1.5 py-0.5 text-amber-300">
                              <Zap size={10} className="inline" /> Ready
                            </span>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Desktop Multi-Source Stream Switcher Modal */}
      {desktopStreamPickerOpen && track && currentItem && (
        <div
          className="fixed inset-0 z-[60] flex items-center justify-center bg-black/65 p-6 backdrop-blur-xs"
          onClick={() => setDesktopStreamPickerOpen(false)}
        >
          <div
            data-testid="desktop-stream-picker-modal"
            className="border-border bg-background text-foreground flex max-h-[80vh] w-full max-w-lg flex-col rounded-2xl border shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="border-border flex items-center justify-between border-b px-4 py-3">
              <div className="min-w-0 flex-1 pe-2">
                <div className="flex items-center gap-1.5 text-sm font-extrabold">
                  <ArrowLeftRight size={15} /> Switch Audio Stream
                </div>
                <div className="truncate text-[11px] opacity-70">
                  {track.title} — {artistName}
                </div>
              </div>
              <button
                type="button"
                onClick={() => setDesktopStreamPickerOpen(false)}
                className="border-border rounded-md border px-2.5 py-1 text-xs font-bold"
              >
                Close
              </button>
            </div>

            <div className="px-4 pt-3">
              <button
                type="button"
                disabled={searchingAllStreams}
                onClick={() => void handleSearchAllStreams(false)}
                className="bg-primary text-primary-foreground flex w-full items-center justify-center gap-2 rounded-xl py-2 text-xs font-extrabold shadow transition disabled:opacity-60"
              >
                {searchingAllStreams ? (
                  <Loader2 size={14} className="animate-spin" />
                ) : (
                  <RefreshCw size={14} />
                )}
                <span>
                  {searchingAllStreams
                    ? 'Searching all streaming sources...'
                    : 'Search All Streaming Sources'}
                </span>
              </button>
            </div>

            <div className="flex-1 space-y-1.5 overflow-y-auto p-4">
              {isTrackDownloaded && !isOfflineBypassed(currentItem.id) && (
                <div className="flex items-center justify-between gap-2 rounded-xl border border-emerald-400/35 bg-emerald-500/20 px-3 py-2.5 text-left">
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-xs font-bold text-emerald-200">
                      ▶ Playing Offline Download (Local File)
                    </div>
                    <div className="mt-0.5 text-[10px] text-emerald-100/80">
                      Playing from local cache. Select an online stream below to
                      switch.
                    </div>
                  </div>
                  <Check size={16} className="shrink-0 text-emerald-300" />
                </div>
              )}
              {(track.streamCandidates ?? []).length === 0 ? (
                <div className="rounded-xl border border-dashed p-6 text-center text-xs opacity-70">
                  {searchingAllStreams
                    ? 'Searching all streaming sources...'
                    : 'No cached stream candidates yet. Click Search All Streaming Sources above!'}
                </div>
              ) : (
                (track.streamCandidates ?? []).map((cand, idx) => {
                  const isActive =
                    idx === 0 &&
                    !cand.failed &&
                    !(isTrackDownloaded && !isOfflineBypassed(currentItem.id));
                  const providerLabel =
                    cand.source?.provider?.replace(/^nuclear:/, '') || 'stream';
                  return (
                    <button
                      key={`${cand.source?.provider ?? 'p'}-${cand.id}-${idx}`}
                      type="button"
                      onClick={() => {
                        useQueueStore
                          .getState()
                          .selectCandidate(currentItem.id, cand.id);
                        playbackManager.play();
                        setDesktopStreamPickerOpen(false);
                        toast.success(
                          `🔀 Switched stream: ${cand.title || cand.id}`,
                        );
                      }}
                      className={`flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-left transition ${
                        isActive
                          ? 'bg-primary text-primary-foreground border-transparent font-bold shadow'
                          : 'border-border bg-black/15 hover:bg-black/25'
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-bold">
                          {isActive ? '▶ ' : ''}
                          {cand.title || cand.id}
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] opacity-75">
                          <span className="rounded bg-black/25 px-1.5 py-0.5 font-mono uppercase">
                            {providerLabel}
                          </span>
                          {cand.durationMs ? (
                            <span className="font-mono">
                              {formatSeconds(cand.durationMs / 1000)}
                            </span>
                          ) : null}
                          {cand.failed && (
                            <span className="text-rose-400">• Failed</span>
                          )}
                        </div>
                      </div>
                      {isActive && <Check size={16} className="shrink-0" />}
                    </button>
                  );
                })
              )}
            </div>

            <div className="shrink-0">
              <ConnectedStreamVerification />
            </div>
          </div>
        </div>
      )}
      <ClearQueueDialog
        isOpen={clearQueueDialogOpen}
        itemCount={queueItems.length}
        onClose={() => setClearQueueDialogOpen(false)}
        onConfirm={() => {
          setClearQueueDialogOpen(false);
          clearQueue();
        }}
      />
      <RemoveDownloadDialog
        isOpen={removeDialogOpen}
        trackTitle={track?.title}
        onClose={() => setRemoveDialogOpen(false)}
        onConfirm={async () => {
          setRemoveDialogOpen(false);
          if (track) {
            await removeDownload(track);
          }
        }}
      />
    </>
  );
};
