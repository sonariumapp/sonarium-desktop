import { useLocation, useNavigate } from '@tanstack/react-router';
import { invoke } from '@tauri-apps/api/core';
import { BaseDirectory, writeFile } from '@tauri-apps/plugin-fs';
import {
  AlertCircle,
  Bookmark,
  Check,
  ChevronDown,
  Dices,
  Disc,
  Download,
  FolderDown,
  FolderSearch,
  Heart,
  Home,
  ListMusic,
  Loader2,
  MicVocal,
  Moon,
  Music2,
  Pause,
  Play,
  RefreshCw,
  Repeat,
  Repeat1,
  RotateCcw,
  RotateCw,
  Send,
  Share2,
  Shuffle,
  SkipBack,
  SkipForward,
  Sliders,
  Sparkles,
  Trash2,
  Trophy,
  Upload,
  X,
  Zap,
} from 'lucide-react';
import { parseBlob } from 'music-metadata';
import { FC, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';

import {
  cleanTitle,
  pickArtwork,
  type RepeatMode,
  type Track,
} from '@nuclearplayer/model';
import { Button, Dialog, MarqueeText } from '@nuclearplayer/ui';

import { useCoreSetting } from '../hooks/useCoreSetting';
import { useCurrentQueueItem } from '../hooks/useCurrentQueueItem';
import { useLocalLibraryScan } from '../hooks/useLocalLibraryScan';
import { useQueue } from '../hooks/useQueue';
import { useStreamVerification } from '../hooks/useStreamVerification';
import { useTrackActions } from '../hooks/useTrackActions';
import { haptic } from '../services/androidMediaBridge';
import { spinForgottenGem } from '../services/endlessRadio';
import { useKaraokeAiStore } from '../services/karaokeAi';
import {
  getActiveLyricLine,
  isAiInstrumentalUrl,
  shuffleRemainingQueue,
  useMobileEnhancementsStore,
  type LrcLine,
} from '../services/mobileEnhancements';
import { useP2pSyncStore } from '../services/p2pSync';
import { playbackManager } from '../services/playback';
import { shareTrack } from '../services/shareService';
import { resolveAllProviderCandidates } from '../services/streamingHost';
import { isOfflineBypassed } from '../services/streamResolution/offlineBypass';
import {
  shareTrackVibeCard,
  shareWrappedCard,
} from '../services/vibeCardGenerator';
import {
  computeListeningPersona,
  computeListeningStreak,
  useWrappedStatsStore,
} from '../services/wrappedStats';
import { useCustomWallpaperStore } from '../stores/customWallpaperStore';
import { getTrackDownloadKey, useDownloadStore } from '../stores/downloadStore';
import { usePlaylistStore } from '../stores/playlistStore';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSoundStore } from '../stores/soundStore';
import { useUpdaterStore } from '../stores/updaterStore';
import { ensureDir } from '../utils/path';
import { AudioDspPanel } from './AudioDspPanel';
import { BeatVisualizer } from './BeatVisualizer';
import { ConnectedStreamVerification } from './ConnectedStreamVerification';
import { CustomWallpaperSection } from './CustomWallpaperSection';
import { FakeBankModal } from './FakeBankModal';
import { LiveLyricTicker } from './LiveLyricTicker';
import { P2pSyncPanel } from './P2pSyncPanel';
import { SpotifyAccountSyncPanel } from './SpotifyAccountSyncPanel';

const formatSeconds = (sec: number): string => {
  if (!Number.isFinite(sec) || sec < 0) {
    return '0:00';
  }
  const total = Math.floor(sec);
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
};

const EqualizerBars: FC<{ playing: boolean }> = ({ playing }) => (
  <span className="inline-flex h-3 items-end gap-[2px]" aria-hidden="true">
    {[0, 0.2, 0.4].map((delay, i) => (
      <span
        key={i}
        className="nuclear-eq-bar w-[2.5px] rounded-full bg-current"
        style={{
          height: '100%',
          animationDelay: `${delay}s`,
          animationPlayState: playing ? 'running' : 'paused',
          transform: playing ? undefined : 'scaleY(0.35)',
        }}
      />
    ))}
  </span>
);

// Position-driven UI lives in its own subscribers so the shell does not
// re-render on every playback timeupdate tick.
const MiniPlayerProgress: FC = () => {
  const position = useSoundStore((s) => s.seek);
  const duration = useSoundStore((s) => s.duration);
  const progressPercent =
    duration > 0 ? Math.min(100, (position / duration) * 100) : 0;
  return (
    <div className="bg-foreground/10 absolute top-0 right-0 left-0 h-[2px]">
      <div
        className="bg-primary h-full transition-[width] duration-150"
        style={{ width: `${progressPercent}%` }}
      />
    </div>
  );
};

const SKIP_SECONDS = 10;

const NowPlayingSeekBar: FC<{ trackId?: string }> = ({ trackId }) => {
  const position = useSoundStore((s) => s.seek);
  const duration = useSoundStore((s) => s.duration);
  const [scrubTime, setScrubTime] = useState<number | null>(null);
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
  }, [trackId]);

  const handleSeekSkip = (deltaSeconds: number) => {
    haptic('light');
    const { seek: pos } = useSoundStore.getState();
    useSoundStore.getState().seekTo(pos + deltaSeconds);
  };

  return (
    <div className="space-y-1">
      <div className="flex items-center gap-2">
        <button
          className="relative flex size-9 shrink-0 items-center justify-center rounded-full text-current/80 transition after:absolute after:-inset-1.5 after:rounded-full after:content-[''] active:scale-90 active:bg-white/10"
          onClick={() => handleSeekSkip(-SKIP_SECONDS)}
          aria-label={`Skip back ${SKIP_SECONDS} seconds`}
        >
          <span className="relative">
            <RotateCcw size={21} />
            <span className="absolute inset-0 flex items-center justify-center text-[8px] leading-none font-bold">
              {SKIP_SECONDS}
            </span>
          </span>
        </button>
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
          className="seek-slider relative min-w-0 flex-1 cursor-pointer after:absolute after:inset-x-0 after:-inset-y-3 after:content-['']"
          style={
            {
              '--seek-progress': `${
                duration > 0 ? (position / duration) * 100 : 0
              }%`,
            } as React.CSSProperties
          }
        />
        <button
          className="relative flex size-9 shrink-0 items-center justify-center rounded-full text-current/80 transition after:absolute after:-inset-1.5 after:rounded-full after:content-[''] active:scale-90 active:bg-white/10"
          onClick={() => handleSeekSkip(SKIP_SECONDS)}
          aria-label={`Skip forward ${SKIP_SECONDS} seconds`}
        >
          <span className="relative">
            <RotateCw size={21} />
            <span className="absolute inset-0 flex items-center justify-center text-[8px] leading-none font-bold">
              {SKIP_SECONDS}
            </span>
          </span>
        </button>
      </div>
      <div className="mt-1 flex justify-between text-[11px] text-current/60 tabular-nums">
        <span>{formatSeconds(scrubTime ?? position)}</span>
        <span>{formatSeconds(duration)}</span>
      </div>
    </div>
  );
};

const LoopAndBookmarkControls: FC<{
  track: Track;
  dlKey: string;
}> = ({ dlKey }) => {
  const loopA = useMobileEnhancementsStore((s) => s.loopA);
  const loopB = useMobileEnhancementsStore((s) => s.loopB);
  const trackBookmarks = useMobileEnhancementsStore((s) => s.trackBookmarks);
  const setLoopA = useMobileEnhancementsStore((s) => s.setLoopA);
  const setLoopB = useMobileEnhancementsStore((s) => s.setLoopB);
  const clearLoop = useMobileEnhancementsStore((s) => s.clearLoop);
  const setTrackBookmark = useMobileEnhancementsStore((s) => s.setTrackBookmark);

  const savedDrop = dlKey ? trackBookmarks[dlKey] : undefined;

  return (
    <div className="flex flex-wrap items-center justify-between gap-1.5 text-[11px] font-bold">
      <div className="flex items-center gap-1">
        <button
          onClick={() => {
            haptic('light');
            const pos = useSoundStore.getState().seek;
            setLoopA(pos);
            toast.info(`Loop A set at ${formatSeconds(pos)}`);
          }}
          className={`rounded-full px-2.5 py-1 transition active:scale-95 ${
            loopA !== null
              ? 'bg-primary text-primary-foreground'
              : 'surface-muted opacity-85'
          }`}
        >
          A{loopA !== null ? ` ${formatSeconds(loopA)}` : ''}
        </button>
        <button
          onClick={() => {
            haptic('light');
            const pos = useSoundStore.getState().seek;
            if (loopA === null) {
              toast.info('Set point A first');
              return;
            }
            if (pos <= loopA + 0.5) {
              toast.info('Point B must be after point A');
              return;
            }
            setLoopB(pos);
            toast.info(
              `Looping ${formatSeconds(loopA)} -> ${formatSeconds(pos)}`,
            );
          }}
          className={`rounded-full px-2.5 py-1 transition active:scale-95 ${
            loopB !== null
              ? 'bg-primary text-primary-foreground animate-pulse'
              : 'surface-muted opacity-85'
          }`}
        >
          B{loopB !== null ? ` ${formatSeconds(loopB)}` : ''}
        </button>
        {(loopA !== null || loopB !== null) && (
          <button
            onClick={() => {
              haptic('light');
              clearLoop();
            }}
            className="surface-muted rounded-full px-2 py-1 opacity-75 active:scale-95"
            title="Clear A-B Loop"
          >
            x
          </button>
        )}
      </div>

      <div className="flex items-center gap-1">
        {savedDrop !== undefined ? (
          <>
            <button
              onClick={() => {
                haptic('medium');
                useSoundStore.getState().seekTo(savedDrop);
                playbackManager.play();
              }}
              className="flex items-center gap-1 rounded-full bg-amber-500/20 px-2.5 py-1 text-amber-400 active:scale-95"
            >
              <Bookmark size={11} fill="currentColor" />
              <span>Drop {formatSeconds(savedDrop)}</span>
            </button>
            <button
              onClick={() => {
                haptic('light');
                if (dlKey) {
                  setTrackBookmark(dlKey, null);
                }
              }}
              className="surface-muted rounded-full px-2 py-1 opacity-70 active:scale-95"
              title="Clear Drop Bookmark"
            >
              x
            </button>
          </>
        ) : (
          <button
            onClick={() => {
              haptic('medium');
              const pos = useSoundStore.getState().seek;
              if (dlKey) {
                setTrackBookmark(dlKey, pos);
                toast.success(`Saved Drop bookmark at ${formatSeconds(pos)}`);
              }
            }}
            className="surface-muted flex items-center gap-1 rounded-full px-2.5 py-1 opacity-85 active:scale-95"
          >
            <Bookmark size={11} />
            <span>Mark Drop</span>
          </button>
        )}
      </div>
    </div>
  );
};

const SyncedLyricsList: FC<{
  lines: LrcLine[];
  track?: Track;
  artistName: string;
  coverUrl?: string;
  dominantColor: string;
}> = ({ lines, track, artistName, coverUrl, dominantColor }) => {
  const activeLyricIndex = useSoundStore(
    (s) => getActiveLyricLine(lines, s.seek).index,
  );
  const activeLyricRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (activeLyricIndex >= 0) {
      activeLyricRef.current?.scrollIntoView({
        behavior: 'smooth',
        block: 'center',
      });
    }
  }, [activeLyricIndex]);

  return (
    <div className="space-y-4 py-6 pb-20">
      {lines.map((line, idx) => {
        const isActive = idx === activeLyricIndex;
        const isPast = idx < activeLyricIndex;
        return (
          <button
            key={`${line.timeSec}-${idx}`}
            ref={isActive ? activeLyricRef : undefined}
            onClick={() => {
              haptic('light');
              useSoundStore.getState().seekTo(line.timeSec);
              playbackManager.play();
            }}
            className={`flex min-h-[44px] w-full flex-col items-start px-2 text-left transition-all duration-300 ${
              isActive
                ? 'text-foreground text-[1.5rem] leading-snug font-extrabold opacity-100'
                : isPast
                  ? 'text-muted-foreground text-lg leading-snug font-semibold opacity-40'
                  : 'text-muted-foreground text-lg leading-snug font-semibold opacity-70 hover:opacity-100'
            }`}
          >
            <span>{line.text}</span>
            {isActive && track && (
              <span
                role="button"
                onClick={(e) => {
                  e.stopPropagation();
                  haptic('medium');
                  void shareTrackVibeCard({
                    title: track.title,
                    artist: artistName,
                    coverUrl,
                    dominantColor,
                    lyricLine: line.text,
                  });
                }}
                className="surface-muted mt-1 inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-bold opacity-85"
              >
                <Share2 size={10} /> Share Quote Card
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
};

export const MobileAndroidShell: FC = () => {
  const navigate = useNavigate();
  const location = useLocation();
  const currentItem = useCurrentQueueItem();
  const { items: queueItems, currentIndex } = useQueue();
  const goToNext = useQueueStore((s) => s.goToNext);
  const goToPrevious = useQueueStore((s) => s.goToPrevious);
  const goToId = useQueueStore((s) => s.goToId);
  const clearQueue = useQueueStore((s) => s.clearQueue);

  const status = useSoundStore((s) => s.status);
  const srcUrl = useSoundStore((s) => s.src?.url);
  const isPlaying = status === 'playing';
  const streamVerification = useStreamVerification();

  const [shuffleEnabled, setShuffleEnabled] =
    useCoreSetting<boolean>('playback.shuffle');
  const [repeatMode, setRepeatMode] =
    useCoreSetting<RepeatMode>('playback.repeat');
  const [autoDownloadPlayed, setAutoDownloadPlayed] = useCoreSetting<boolean>(
    'playback.autoDownloadPlayed',
  );
  const [exportDownloadsToPublic, setExportDownloadsToPublic] =
    useCoreSetting<boolean>('playback.exportDownloadsToPublicFolder');
  const customWallpaperEnabled = useCustomWallpaperStore((s) => s.enabled);
  const customWallpaperImageDataUrl = useCustomWallpaperStore(
    (s) => s.imageDataUrl,
  );
  const customWallpaperDim = useCustomWallpaperStore((s) => s.dim);

  const trackActions = useTrackActions();
  const downloadedItems = useDownloadStore((s) => s.items);
  const downloadingKeys = useDownloadStore((s) => s.downloadingKeys);
  const downloadStates = useDownloadStore((s) => s.downloadStates);
  const batchProgress = useDownloadStore((s) => s.batchProgress);
  const downloadTrack = useDownloadStore((s) => s.downloadTrack);
  const downloadTracks = useDownloadStore((s) => s.downloadTracks);
  const retryDownload = useDownloadStore((s) => s.retryDownload);
  const cancelBatch = useDownloadStore((s) => s.cancelBatch);
  const dismissFailedDownload = useDownloadStore(
    (s) => s.dismissFailedDownload,
  );
  const removeDownload = useDownloadStore((s) => s.removeDownload);
  const clearAllDownloads = useDownloadStore((s) => s.clearAllDownloads);

  const activeDownloads = Object.values(downloadStates).filter(
    (state) => state.phase !== 'failed',
  );
  const failedDownloads = Object.values(downloadStates).filter(
    (state) => state.phase === 'failed',
  );
  const activePhase = activeDownloads.some(
    (state) => state.phase === 'verifying',
  )
    ? 'Verifying'
    : 'Downloading';
  const activeProgress = activeDownloads.find(
    (state) => state.progress != null,
  )?.progress;

  const {
    nowPlayingOpen,
    nowPlayingTab,
    sleepEndAt,
    oledBlackMode,
    sponsorBlockEnabled,
    preResolveEnabled,
    playbackSpeed,
    preservePitch,
    syncedLyrics,
    plainLyrics,
    lyricsLoading,
    preResolvedIds,
    visualizerEnabled,
    floatingLyricsEnabled,
    karaokeEnabled,
    karaokeMode,
    artworkPlayerTheme,
    dominantColor,
    setNowPlayingOpen,
    setNowPlayingTab,
    setOledBlackMode,
    setArtworkPlayerTheme,
    setFloatingLyricsEnabled,
    setSponsorBlockEnabled,
    setPreResolveEnabled,
    setKaraokeEnabled,
    setKaraokeMode,
    cycleSleepTimer,
  } = useMobileEnhancementsStore();

  const karaokeAiStage = useKaraokeAiStore((s) => s.stage);
  const karaokeAiPercent = useKaraokeAiStore((s) => s.percent);

  const wrappedTotalSeconds = useWrappedStatsStore((s) => s.totalSeconds);
  const wrappedTotalPlays = useWrappedStatsStore((s) => s.totalPlays);
  const wrappedArtistStats = useWrappedStatsStore((s) => s.artistStats);
  const wrappedTrackStats = useWrappedStatsStore((s) => s.trackStats);
  const wrappedHourBuckets = useWrappedStatsStore((s) => s.hourBuckets);
  const wrappedActiveDays = useWrappedStatsStore((s) => s.activeDays);

  const p2pPeerAddress = useP2pSyncStore((s) => s.peerAddress);
  const sendHandoffToPeer = useP2pSyncStore((s) => s.sendHandoffToPeer);

  const isUpdateAvailable = useUpdaterStore((s) => s.isUpdateAvailable);
  const updateInfo = useUpdaterStore((s) => s.updateInfo);
  const isUpdateDownloading = useUpdaterStore((s) => s.isDownloading);
  const updateProgress = useUpdaterStore((s) => s.downloadProgress);
  const downloadUpdate = useUpdaterStore((s) => s.downloadUpdate);

  const offlineDrawerOpen = useMobileEnhancementsStore(
    (s) => s.offlineDrawerOpen,
  );
  const setOfflineDrawerOpen = useMobileEnhancementsStore(
    (s) => s.setOfflineDrawerOpen,
  );
  const streamPickerOpen = useMobileEnhancementsStore(
    (s) => s.mobileStreamPickerOpen,
  );
  const setStreamPickerOpen = useMobileEnhancementsStore(
    (s) => s.setMobileStreamPickerOpen,
  );

  const [hubTab, setHubTab] = useState<
    'offline' | 'spotify' | 'wrapped' | 'p2p'
  >('offline');
  const [clearDownloadsOpen, setClearDownloadsOpen] = useState(false);
  const [fakeBankOpen, setFakeBankOpen] = useState(false);
  const [vinylMode, setVinylMode] = useState(false);
  const [searchingAllStreams, setSearchingAllStreams] = useState(false);
  const [heartBurstKey, setHeartBurstKey] = useState(0);
  const [sleepRemainingMin, setSleepRemainingMin] = useState<number | null>(
    null,
  );
  const localAudioInputRef = useRef<HTMLInputElement | null>(null);
  const { scan: scanLocalLibrary, isScanning: isScanningLibrary } =
    useLocalLibraryScan();
  const backupInputRef = useRef<HTMLInputElement | null>(null);
  const lastArtTapRef = useRef<number>(0);
  const autoSearchedStreamItemRef = useRef<string | null>(null);

  useEffect(() => {
    const key = 'nuclear.mobile.permissionsPrompted.v1';
    if (localStorage.getItem(key)) {
      return;
    }
    const android = window.NuclearAndroid;
    if (!android) {
      return;
    }
    localStorage.setItem(key, '1');
    const needsBattery =
      android.isIgnoringBatteryOptimizations &&
      !android.isIgnoringBatteryOptimizations();
    if (needsBattery) {
      toast('Allow background playback and saving', {
        description:
          'Disable battery optimizations for uninterrupted playback, and allow storage/media access when prompted so downloads can be saved.',
        action: {
          label: 'Allow',
          onClick: () => android.requestIgnoreBatteryOptimizations?.(),
        },
        duration: 12000,
      });
    } else {
      toast('Background playback and saving', {
        description:
          'If Android asks for notification or media/storage access, allow it so playback and downloads work reliably.',
        duration: 8000,
      });
    }
  }, []);

  useEffect(() => {
    const readSystemFontScale = (): number => {
      if (typeof document === 'undefined' || typeof window === 'undefined') {
        return 1;
      }
      try {
        const probe = document.createElement('span');
        probe.style.cssText =
          'position:absolute;visibility:hidden;white-space:pre;font-size:100px;line-height:0;';
        document.body.appendChild(probe);
        const size = parseFloat(window.getComputedStyle(probe).fontSize) || 100;
        probe.remove();
        return size / 100;
      } catch {
        return 1;
      }
    };
    const applyDeviceScale = () => {
      const w = Math.min(window.innerWidth, window.innerHeight);
      const h = Math.max(window.innerWidth, window.innerHeight);
      const widthScale = Math.max(0.92, Math.min(1.18, w / 390));
      const fontScale = Math.min(Math.max(1, readSystemFontScale()), 1.3);
      const scale = Math.max(0.85, Math.min(widthScale, 1.3 / fontScale));
      document.documentElement.style.fontSize = `${(16 * scale).toFixed(2)}px`;
      document.documentElement.style.setProperty(
        '--app-device-scale',
        String(scale),
      );
      document.documentElement.dataset.deviceClass =
        w >= 700 ? 'tablet' : h < 700 ? 'small-phone' : 'phone';
    };
    applyDeviceScale();
    window.addEventListener('resize', applyDeviceScale);
    window.addEventListener('orientationchange', applyDeviceScale);
    return () => {
      window.removeEventListener('resize', applyDeviceScale);
      window.removeEventListener('orientationchange', applyDeviceScale);
    };
  }, []);

  const touchStartRef = useRef<{ x: number; y: number } | null>(null);
  const sheetTouchStartRef = useRef<{ x: number; y: number } | null>(null);

  const track = currentItem?.track;
  const coverUrl = track
    ? (pickArtwork(track.artwork, 'thumbnail', 512)?.url ??
      pickArtwork(track.album?.artwork, 'thumbnail', 512)?.url)
    : undefined;
  const miniCoverUrl = track
    ? (pickArtwork(track.artwork, 'thumbnail', 64)?.url ??
      pickArtwork(track.album?.artwork, 'thumbnail', 64)?.url ??
      coverUrl)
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

  const wrappedSummary = useMemo(() => {
    const persona = computeListeningPersona(wrappedHourBuckets);
    const streak = computeListeningStreak(wrappedActiveDays);
    const mins = Math.round(wrappedTotalSeconds / 60);
    const topArtists = Object.values(wrappedArtistStats)
      .sort((a, b) => b.seconds - a.seconds || b.plays - a.plays)
      .slice(0, 5);
    const topTracks = Object.values(wrappedTrackStats)
      .sort((a, b) => b.seconds - a.seconds || b.plays - a.plays)
      .slice(0, 5);
    return { persona, streak, mins, topArtists, topTracks };
  }, [
    wrappedActiveDays,
    wrappedArtistStats,
    wrappedHourBuckets,
    wrappedTotalSeconds,
    wrappedTrackStats,
  ]);

  const downloadedCount = useMemo(
    () => Object.keys(downloadedItems).length,
    [downloadedItems],
  );

  const handleToggleShuffle = () => {
    haptic('light');
    setShuffleEnabled(!shuffleEnabled);
  };

  const handleToggleRepeat = () => {
    haptic('light');
    const modes: RepeatMode[] = ['off', 'all', 'one'];
    const idx = modes.indexOf(repeatMode ?? 'off');
    setRepeatMode(modes[(idx + 1) % modes.length]);
  };

  const handleCycleSleepTimer = () => {
    haptic('light');
    cycleSleepTimer();
  };

  useEffect(() => {
    if (!sleepEndAt) {
      setSleepRemainingMin(null);
      return;
    }
    const tick = () => {
      const leftMs = sleepEndAt - Date.now();
      setSleepRemainingMin(
        leftMs > 0 ? Math.max(1, Math.ceil(leftMs / 60_000)) : null,
      );
    };
    tick();
    const id = window.setInterval(tick, 10_000);
    return () => window.clearInterval(id);
  }, [sleepEndAt]);

  const persistLocalFile = useCallback(
    async (file: File, suffix = ''): Promise<string | null> => {
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        const digest = await crypto.subtle.digest('SHA-256', bytes);
        const hash = Array.from(new Uint8Array(digest))
          .map((byte) => byte.toString(16).padStart(2, '0'))
          .join('')
          .slice(0, 20);
        const ext = (file.name.match(/\.[^.]+$/)?.[0] ?? '.bin').toLowerCase();
        const fileName = `local-${hash}${suffix}${ext}`;
        await ensureDir('downloads');
        await writeFile(`downloads/${fileName}`, bytes, {
          baseDir: BaseDirectory.AppData,
        });
        const port = await invoke<number>('stream_server_port');
        return `http://127.0.0.1:${port}/local/${encodeURIComponent(fileName)}`;
      } catch {
        return null;
      }
    },
    [],
  );

  const handleLocalAudioFiles = async (files: FileList | null) => {
    if (!files || files.length === 0) {
      return;
    }
    const localTracks: Track[] = [];
    for (let i = 0; i < files.length; i++) {
      const file = files[i];
      const blobUrl = URL.createObjectURL(file);
      const stableUrl = (await persistLocalFile(file)) ?? blobUrl;
      const baseName = file.name.replace(/\.[^.]+$/, '');
      let title = baseName;
      let artist = 'Local Audio';
      let album: string | undefined;
      let durationMs: number | undefined;
      let artworkUrl: string | undefined;
      let replayGain: Track['replayGain'];
      let audioFormat:
        | {
            bitrate?: number;
            codec?: string;
            container?: string;
            sampleRate?: number;
            numberOfChannels?: number;
          }
        | undefined;

      try {
        const metadata = await parseBlob(file);
        const common = metadata.common;
        audioFormat = metadata.format;
        title = common.title?.trim() || title;
        artist = common.artist?.trim() || common.artists?.[0]?.trim() || artist;
        album = common.album?.trim();
        if (metadata.format.duration) {
          durationMs = Math.round(metadata.format.duration * 1000);
        }
        const trackGainDb = common.replaygain_track_gain?.dB;
        const albumGainDb = common.replaygain_album_gain?.dB;
        const trackPeak = common.replaygain_track_peak?.ratio;
        const albumPeak = common.replaygain_album_peak?.ratio;
        if (trackGainDb != null || albumGainDb != null) {
          replayGain = { trackGainDb, albumGainDb, trackPeak, albumPeak };
        }
        const picture = common.picture?.[0];
        if (picture?.data) {
          const picBlob = new Blob([new Uint8Array(picture.data)], {
            type: picture.format || 'image/jpeg',
          });
          const picFile = new File(
            [picBlob],
            `cover.${picture.format?.includes('png') ? 'png' : 'jpg'}`,
            { type: picture.format || 'image/jpeg' },
          );
          artworkUrl =
            (await persistLocalFile(picFile, '-cover')) ??
            URL.createObjectURL(picBlob);
        }
      } catch {
        // Fall back to filename parsing
      }

      if (title === baseName && baseName.includes(' - ')) {
        const [artistPart, titlePart] = baseName.split(' - ', 2);
        artist = artist === 'Local Audio' ? artistPart.trim() : artist;
        title = titlePart.trim() || title;
      }

      localTracks.push({
        title: title.trim(),
        artists: [
          {
            name: artist.trim(),
            roles: [],
            source: { provider: 'local', id: `local-artist-${i}-${artist}` },
          },
        ],
        album: album
          ? {
              title: album,
              source: { provider: 'local', id: `local-album-${album}` },
            }
          : undefined,
        durationMs,
        replayGain,
        localFile: {
          fileUri: stableUrl,
          fileSize: file.size,
          format: audioFormat?.container ?? audioFormat?.codec,
          bitrateKbps: audioFormat?.bitrate
            ? Math.round(audioFormat.bitrate / 1000)
            : undefined,
          sampleRateHz: audioFormat?.sampleRate,
          channels: audioFormat?.numberOfChannels,
        },
        artwork: artworkUrl
          ? {
              items: [{ url: artworkUrl, purpose: 'cover' as const }],
            }
          : undefined,
        source: { provider: 'local', id: stableUrl },
        streamCandidates: [
          {
            id: stableUrl,
            title: title.trim(),
            durationMs,
            failed: false,
            lastResolvedAtIso: new Date(Date.now() + 86400000).toISOString(),
            source: { provider: 'local', id: stableUrl },
            stream: {
              url: stableUrl,
              protocol: stableUrl.startsWith('blob:') ? 'file' : 'http',
              durationMs,
              bitrateKbps: audioFormat?.bitrate
                ? Math.round(audioFormat.bitrate / 1000)
                : undefined,
              codec: audioFormat?.codec,
              container: audioFormat?.container,
              mimeType: file.type || undefined,
              contentLengthBytes: file.size,
              source: { provider: 'local', id: stableUrl },
            },
          },
        ],
      });
    }
    const before = useQueueStore.getState().items.length;
    useQueueStore.getState().addToQueue(localTracks);
    const firstImported = useQueueStore.getState().items[before];
    if (firstImported) {
      useQueueStore.getState().goToId(firstImported.id);
    }
    playbackManager.play();
    toast.success(`Added ${localTracks.length} local audio file(s) to queue`);
  };

  const handleScanLocalLibrary = async () => {
    const result = await scanLocalLibrary();
    if (result.tracks.length === 0) {
      return;
    }
    const queued = new Set(
      useQueueStore
        .getState()
        .items.map((item) => item.track.localFile?.fileUri)
        .filter((uri): uri is string => Boolean(uri)),
    );
    const fresh = result.tracks.filter(
      (t) => !t.localFile?.fileUri || !queued.has(t.localFile.fileUri),
    );
    if (fresh.length === 0) {
      toast.info('Local library is already in the queue');
      return;
    }
    const before = useQueueStore.getState().items.length;
    useQueueStore.getState().addToQueue(fresh);
    const first = useQueueStore.getState().items[before];
    if (first) {
      useQueueStore.getState().goToId(first.id);
    }
    playbackManager.play();
  };

  const handleExportBackup = () => {
    try {
      const playlistState = usePlaylistStore.getState();
      const backup = {
        exportedAt: new Date().toISOString(),
        playlistsIndex: playlistState.index,
        playlists: playlistState.playlists,
        queue: useQueueStore.getState().items,
      };
      const blob = new Blob([JSON.stringify(backup, null, 2)], {
        type: 'application/json',
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `nuclear-mobile-backup-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      toast.success('Exported Nuclear backup JSON');
    } catch {
      toast.error('Failed to export backup');
    }
  };

  const handleImportBackup = async (file: File | undefined) => {
    if (!file) {
      return;
    }
    try {
      const text = await file.text();
      const json = JSON.parse(text);
      if (Array.isArray(json.queue) && json.queue.length > 0) {
        const tracks = json.queue.map((i: { track?: Track }) => i.track ?? i);
        useQueueStore.getState().addToQueue(tracks);
        toast.success(`Imported ${tracks.length} tracks from backup`);
      } else if (Array.isArray(json.items)) {
        const tracks = json.items.map((i: { track?: Track }) => i.track ?? i);
        useQueueStore.getState().addToQueue(tracks);
        toast.success(`Imported ${tracks.length} tracks into queue`);
      } else {
        toast.info('Backup file read');
      }
    } catch {
      toast.error('Invalid backup JSON file');
    }
  };

  const handleSearchAllStreams = useCallback(
    async (silentEmpty = false) => {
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
    },
    [currentItem, searchingAllStreams, track],
  );

  useEffect(() => {
    if (
      streamPickerOpen &&
      currentItem &&
      track &&
      (track.streamCandidates?.length ?? 0) <= 1 &&
      !searchingAllStreams &&
      autoSearchedStreamItemRef.current !== currentItem.id
    ) {
      autoSearchedStreamItemRef.current = currentItem.id;
      void handleSearchAllStreams(true);
    }
  }, [streamPickerOpen, currentItem, track, searchingAllStreams, handleSearchAllStreams]);

  const handleArtTap = () => {
    const now = Date.now();
    if (now - lastArtTapRef.current < 320 && track) {
      lastArtTapRef.current = 0;
      haptic('medium');
      if (!isTrackFavorite) {
        trackActions.toggleFavorite(track);
      }
      setHeartBurstKey((k) => k + 1);
    } else {
      lastArtTapRef.current = now;
    }
  };

  return (
    <>
      <input
        ref={localAudioInputRef}
        type="file"
        accept="audio/*,.mp3,.flac,.m4a,.wav,.ogg"
        multiple
        className="hidden"
        onChange={(e) => void handleLocalAudioFiles(e.target.files)}
      />
      <input
        ref={backupInputRef}
        type="file"
        accept=".json,application/json"
        className="hidden"
        onChange={(e) => void handleImportBackup(e.target.files?.[0])}
      />

      {/* Swipeable Android Mini-Player + Bottom Navigation Bar */}
      <div
        className="border-border z-20 flex w-full max-w-full min-w-0 shrink-0 flex-col overflow-hidden border-t"
        style={{
          backgroundColor: oledBlackMode ? '#000000' : 'var(--muted)',
        }}
      >
        <LiveLyricTicker variant="mobile" />
        {track && (
          <div
            className="relative flex cursor-pointer items-center gap-3 px-4 py-2.5 select-none"
            style={{
              backgroundColor: oledBlackMode ? '#000000' : 'var(--muted)',
            }}
            onTouchStart={(e) => {
              const t = e.touches[0];
              touchStartRef.current = { x: t.clientX, y: t.clientY };
            }}
            onTouchEnd={(e) => {
              if (!touchStartRef.current) {
                return;
              }
              const t = e.changedTouches[0];
              const dx = t.clientX - touchStartRef.current.x;
              const dy = t.clientY - touchStartRef.current.y;
              touchStartRef.current = null;
              if (Math.abs(dx) > 55 && Math.abs(dx) > Math.abs(dy)) {
                haptic('medium');
                if (dx < 0) {
                  goToNext();
                } else {
                  goToPrevious();
                }
              } else if (dy < -40) {
                haptic('light');
                setNowPlayingOpen(true);
              }
            }}
            onClick={() => {
              haptic('light');
              setNowPlayingOpen(true);
            }}
          >
            <MiniPlayerProgress />

            <div className="bg-background/60 relative size-11 shrink-0 overflow-hidden rounded-[6px]">
              {miniCoverUrl ? (
                <img
                  src={miniCoverUrl}
                  alt=""
                  decoding="async"
                  className="size-full object-cover"
                />
              ) : (
                <div className="flex size-full items-center justify-center">
                  <Music2 size={18} className="opacity-60" />
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1 py-0.5">
              <div className="flex items-center gap-1.5">
                <MarqueeText
                  className="min-w-0 text-[13px] leading-tight font-semibold"
                  data-testid="mobile-mini-player-title"
                >
                  {cleanTitle(track.title)}
                </MarqueeText>
              </div>
              <div className="mt-0.5 flex items-center gap-1.5 text-[12px] leading-tight opacity-65">
                <span className="truncate">{artistName}</span>
                {isTrackDownloaded && (
                  <span className="shrink-0 text-[10px] font-medium text-emerald-400">
                    • Offline
                  </span>
                )}
                {!isTrackDownloaded && isNextPreResolved && (
                  <span className="shrink-0 text-[10px] font-medium text-amber-400">
                    • Next ready
                  </span>
                )}
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-0.5">
              <button
                className="relative flex size-10 items-center justify-center rounded-full transition-transform after:absolute after:-inset-1 after:rounded-full after:content-[''] active:scale-90"
                onClick={(e) => {
                  e.stopPropagation();
                  haptic('medium');
                  playbackManager.toggle();
                }}
                aria-label="Play or Pause"
              >
                {isPlaying ? (
                  <Pause size={22} fill="currentColor" strokeWidth={0} />
                ) : (
                  <Play size={22} fill="currentColor" strokeWidth={0} />
                )}
              </button>

              <button
                className="relative flex size-10 items-center justify-center rounded-full opacity-80 transition-transform after:absolute after:-inset-1 after:rounded-full after:content-[''] active:scale-90"
                onClick={(e) => {
                  e.stopPropagation();
                  haptic('medium');
                  goToNext();
                }}
                aria-label="Next track"
              >
                <SkipForward size={20} fill="currentColor" strokeWidth={0} />
              </button>
            </div>
          </div>
        )}

        {/* Bottom Navigation Bar */}
        <nav className="border-border/30 grid min-h-[56px] grid-cols-5 items-center border-t px-1 pt-1 pb-[max(0.25rem,env(safe-area-inset-bottom))] text-[10px] font-semibold">
          <button
            className={`flex min-h-[44px] flex-col items-center justify-center gap-1 transition-colors active:scale-95 ${
              location.pathname.startsWith('/dashboard') &&
              !nowPlayingOpen &&
              !offlineDrawerOpen
                ? 'text-primary'
                : 'text-foreground/60'
            }`}
            onClick={() => {
              haptic('light');
              setNowPlayingOpen(false);
              setOfflineDrawerOpen(false);
              void navigate({ to: '/dashboard' });
            }}
          >
            <Home size={20} />
            <span className="leading-none">Home</span>
          </button>

          <button
            className={`flex min-h-[44px] flex-col items-center justify-center gap-1 transition-colors active:scale-95 ${
              location.pathname.startsWith('/playlists') &&
              !nowPlayingOpen &&
              !offlineDrawerOpen
                ? 'text-primary'
                : 'text-foreground/60'
            }`}
            onClick={() => {
              haptic('light');
              setNowPlayingOpen(false);
              setOfflineDrawerOpen(false);
              void navigate({ to: '/playlists' });
            }}
          >
            <ListMusic size={20} />
            <span className="leading-none">Playlists</span>
          </button>

          <button
            className={`flex min-h-[44px] flex-col items-center justify-center gap-1 transition-colors active:scale-95 ${
              location.pathname.startsWith('/lyrics') &&
              !nowPlayingOpen &&
              !offlineDrawerOpen
                ? 'text-primary'
                : 'text-foreground/60'
            }`}
            onClick={() => {
              haptic('light');
              setNowPlayingOpen(false);
              setOfflineDrawerOpen(false);
              void navigate({ to: '/lyrics' });
            }}
          >
            <MicVocal size={20} />
            <span className="leading-none">Lyrics</span>
          </button>

          <button
            className={`flex min-h-[44px] flex-col items-center justify-center gap-1 transition-colors active:scale-95 ${
              nowPlayingOpen && nowPlayingTab === 'dsp'
                ? 'text-primary'
                : 'text-foreground/60'
            }`}
            onClick={() => {
              haptic('light');
              setOfflineDrawerOpen(false);
              setNowPlayingTab('dsp');
              setNowPlayingOpen(true);
            }}
          >
            <Sliders size={20} />
            <span className="leading-none">EQ</span>
          </button>

          <button
            className={`flex min-h-[44px] flex-col items-center justify-center gap-1 transition-colors active:scale-95 ${
              offlineDrawerOpen ? 'text-primary' : 'text-foreground/60'
            }`}
            onClick={() => {
              haptic('light');
              setNowPlayingOpen(false);
              setOfflineDrawerOpen(!offlineDrawerOpen);
            }}
          >
            <FolderDown size={20} />
            <span className="leading-none">Hub ({downloadedCount})</span>
          </button>
        </nav>
      </div>

      {/* Hub Drawer: Offline / Local Library, Spotify Sync, Wrapped & P2P */}
      {offlineDrawerOpen && (
        <div
          className="animate-in slide-in-from-bottom-6 fixed inset-0 z-50 flex flex-col overflow-hidden pt-[max(0.5rem,env(safe-area-inset-top))] duration-200"
          style={{
            backgroundColor: oledBlackMode ? '#000000' : 'var(--background)',
            color: 'var(--foreground)',
          }}
        >
          <div className="border-border flex items-center justify-between border-b px-4 py-3">
            <div className="flex items-center gap-2">
              <Sparkles size={19} className="text-primary" />
              <span className="text-base font-extrabold">Sonarium Hub</span>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                className="rounded-md border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 text-xs font-bold text-amber-400 active:scale-95"
                onClick={() => {
                  haptic('light');
                  setFakeBankOpen(true);
                }}
              >
                Loans
              </button>
              <button
                className="flex min-h-[40px] items-center rounded-md border px-3 text-xs font-bold active:scale-95"
                onClick={() => {
                  haptic('light');
                  setOfflineDrawerOpen(false);
                }}
              >
                Close
              </button>
            </div>
          </div>

          <div className="border-border/60 grid grid-cols-4 gap-1 border-b px-2.5 py-2 text-[11px] font-bold">
            {(
              [
                ['offline', 'Offline'],
                ['spotify', 'Spotify'],
                ['wrapped', 'Wrapped'],
                ['p2p', 'P2P Sync'],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                onClick={() => {
                  haptic('light');
                  setHubTab(key);
                }}
                className={`min-h-[36px] rounded-lg py-1.5 transition active:scale-95 ${
                  hubTab === key
                    ? 'bg-primary text-primary-foreground shadow'
                    : 'surface-muted opacity-75'
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          {hubTab === 'p2p' && (
            <div className="flex-1 overflow-y-auto p-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
              <P2pSyncPanel />
            </div>
          )}

          {hubTab === 'spotify' && (
            <div className="flex-1 overflow-y-auto p-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
              <SpotifyAccountSyncPanel />
            </div>
          )}

          {hubTab === 'wrapped' &&
            (() => {
              const { persona, streak, mins, topArtists, topTracks } =
                wrappedSummary;
              return (
                <div className="flex-1 space-y-4 overflow-y-auto p-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
                  <div
                    className="rounded-2xl border border-white/15 p-5 text-center text-white shadow-xl"
                    style={{
                      backgroundImage: `linear-gradient(135deg, ${dominantColor}, #141024 85%)`,
                      backgroundColor: '#141024',
                    }}
                  >
                    <div className="text-4xl">{persona.emoji}</div>
                    <div className="mt-1 text-xl font-extrabold">
                      {persona.title}
                    </div>
                    <div className="mt-0.5 text-xs opacity-80">
                      {persona.subtitle}
                    </div>

                    <div className="mt-4 grid grid-cols-3 gap-2">
                      <div className="rounded-xl bg-black/30 p-2.5">
                        <div className="text-lg font-extrabold">{mins}</div>
                        <div className="text-[10px] opacity-75">MINUTES</div>
                      </div>
                      <div className="rounded-xl bg-black/30 p-2.5">
                        <div className="text-lg font-extrabold">
                          {wrappedTotalPlays}
                        </div>
                        <div className="text-[10px] opacity-75">PLAYS</div>
                      </div>
                      <div className="rounded-xl bg-black/30 p-2.5">
                        <div className="text-lg font-extrabold">
                          {streak}d
                        </div>
                        <div className="text-[10px] opacity-75">STREAK</div>
                      </div>
                    </div>

                    <button
                      onClick={() => {
                        haptic('medium');
                        shareWrappedCard(dominantColor);
                      }}
                      className="mt-4 inline-flex items-center gap-1.5 rounded-full bg-white px-4 py-2 text-xs font-extrabold text-black shadow transition active:scale-95"
                    >
                      <Share2 size={14} /> Share Wrapped Card
                    </button>
                  </div>

                  <div className="border-border space-y-2 rounded-xl border p-3">
                    <div className="flex items-center gap-1.5 text-xs font-extrabold">
                      <Trophy size={14} /> Top Artists
                    </div>
                    {topArtists.length === 0 ? (
                      <div className="py-3 text-center text-xs opacity-60">
                        Play some songs to build your on-device Wrapped!
                      </div>
                    ) : (
                      topArtists.map((artist, idx) => (
                        <div
                          key={artist.name}
                          className="surface-muted flex items-center justify-between rounded-lg px-3 py-2 text-xs"
                        >
                          <span className="truncate font-bold">
                            {idx + 1}. {artist.name}
                          </span>
                          <span className="shrink-0 font-mono text-[11px] opacity-75">
                            {artist.plays} plays ·{' '}
                            {Math.max(1, Math.round(artist.seconds / 60))}m
                          </span>
                        </div>
                      ))
                    )}
                  </div>

                  {topTracks.length > 0 && (
                    <div className="border-border space-y-2 rounded-xl border p-3">
                      <div className="text-xs font-extrabold">
                        Most Played Tracks
                      </div>
                      {topTracks.map((t, idx) => (
                        <div
                          key={t.key}
                          className="surface-muted flex items-center justify-between rounded-lg px-3 py-2 text-xs"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="truncate font-bold">
                              {idx + 1}. {t.title}
                            </div>
                            <div className="truncate text-[11px] opacity-70">
                              {t.artist}
                            </div>
                          </div>
                          <span className="ml-2 shrink-0 font-mono text-[11px] opacity-75">
                            {t.plays}x
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              );
            })()}

          {hubTab === 'offline' && (
            <div className="flex-1 space-y-4 overflow-y-auto p-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
              {isUpdateAvailable && updateInfo && (
                <div className="flex items-center justify-between gap-2 rounded-xl border border-emerald-500/40 bg-emerald-500/15 px-3.5 py-2.5 text-xs">
                  <div className="min-w-0 flex-1">
                    <div className="font-extrabold text-emerald-400">
                      Update available: v{updateInfo.version}
                    </div>
                    <div className="truncate text-[11px] opacity-80">
                      {isUpdateDownloading
                        ? `Downloading ${Math.round(updateProgress)}%`
                        : 'Tap to download and install update'}
                    </div>
                  </div>
                  <button
                    disabled={isUpdateDownloading}
                    onClick={() => void downloadUpdate()}
                    className="bg-primary text-primary-foreground rounded-lg px-3 py-1.5 text-xs font-bold disabled:opacity-50"
                  >
                    {isUpdateDownloading ? 'Downloading...' : 'Update'}
                  </button>
                </div>
              )}

              {window.NuclearAndroid?.isIgnoringBatteryOptimizations &&
                !window.NuclearAndroid.isIgnoringBatteryOptimizations() && (
                  <button
                    onClick={() => {
                      haptic('medium');
                      window.NuclearAndroid?.requestIgnoreBatteryOptimizations?.();
                    }}
                    className="border-border surface-muted flex w-full items-center justify-between gap-2 rounded-md border-(length:--border-width) px-3.5 py-2.5 text-left text-xs transition active:scale-95"
                  >
                    <div>
                      <div className="font-extrabold">
                        Fix background playback stopping
                      </div>
                      <div className="text-[11px] opacity-85">
                        Allow unrestricted battery so Android does not freeze
                        playback when the screen is off.
                      </div>
                    </div>
                    <Zap size={18} className="text-accent-orange shrink-0" />
                  </button>
                )}

              <button
                className="bg-primary text-primary-foreground flex w-full items-center justify-center gap-2 rounded-xl py-2.5 text-xs font-extrabold shadow transition active:scale-95"
                onClick={() => {
                  haptic('heavy');
                  void spinForgottenGem().then((picked) => {
                    if (picked) {
                      setOfflineDrawerOpen(false);
                    }
                  });
                }}
              >
                <Dices size={16} />
                <span>Spin Forgotten Gem Roulette</span>
              </button>

              <div className="grid grid-cols-3 gap-2">
                <button
                  className="border-border surface-card flex min-h-11 items-center justify-center gap-1.5 rounded-md border px-2 text-[11px] font-bold active:scale-95"
                  onClick={() => localAudioInputRef.current?.click()}
                >
                  <Disc size={15} />
                  <span>Local files</span>
                </button>
                <button
                  className="border-border surface-card flex min-h-11 items-center justify-center gap-1.5 rounded-md border px-2 text-[11px] font-bold active:scale-95"
                  onClick={() =>
                    void downloadTracks(queueItems.map((i) => i.track))
                  }
                >
                  <Download size={15} />
                  <span>Queue</span>
                </button>
                <button
                  className="border-border surface-card flex min-h-11 items-center justify-center gap-1.5 rounded-md border px-2 text-[11px] font-bold active:scale-95 disabled:opacity-60"
                  disabled={isScanningLibrary}
                  onClick={() => void handleScanLocalLibrary()}
                >
                  {isScanningLibrary ? (
                    <Loader2 size={15} className="animate-spin" />
                  ) : (
                    <FolderSearch size={15} />
                  )}
                  <span>{isScanningLibrary ? 'Scanning...' : 'Scan'}</span>
                </button>
              </div>

              <div className="grid grid-cols-2 gap-2">
                <button
                  className="border-border surface-card flex min-h-10 items-center justify-center gap-2 rounded-md border px-2 text-[11px] font-bold active:scale-95"
                  onClick={handleExportBackup}
                >
                  <FolderDown size={14} />
                  <span>Export Backup JSON</span>
                </button>
                <button
                  className="border-border surface-card flex min-h-10 items-center justify-center gap-2 rounded-md border px-2 text-[11px] font-bold active:scale-95"
                  onClick={() => backupInputRef.current?.click()}
                >
                  <Upload size={14} />
                  <span>Import Backup JSON</span>
                </button>
              </div>

              {/* Smart & Appearance Toggles */}
              <div className="border-border surface-card space-y-2 rounded-lg border p-3 text-xs font-semibold">
                <label className="flex items-center justify-between">
                  <span>Smart Stream Pre-Resolving</span>
                  <input
                    type="checkbox"
                    checked={preResolveEnabled}
                    onChange={(e) => setPreResolveEnabled(e.target.checked)}
                  />
                </label>
                <label className="flex items-center justify-between">
                  <span>Auto-download played songs</span>
                  <input
                    type="checkbox"
                    checked={Boolean(autoDownloadPlayed)}
                    onChange={(e) => {
                      haptic('light');
                      void setAutoDownloadPlayed(e.target.checked);
                    }}
                  />
                </label>
                <label className="flex items-center justify-between">
                  <span>Export copy to Downloads/Nuclear/</span>
                  <input
                    type="checkbox"
                    checked={Boolean(exportDownloadsToPublic)}
                    onChange={(e) => {
                      haptic('light');
                      void setExportDownloadsToPublic(e.target.checked);
                    }}
                  />
                </label>
                <label className="flex items-center justify-between">
                  <span>SponsorBlock Auto-Skip</span>
                  <input
                    type="checkbox"
                    checked={sponsorBlockEnabled}
                    onChange={(e) => setSponsorBlockEnabled(e.target.checked)}
                  />
                </label>
                <label className="flex items-center justify-between">
                  <span>Live Floating Lyric Bar</span>
                  <input
                    type="checkbox"
                    checked={floatingLyricsEnabled}
                    onChange={(e) => setFloatingLyricsEnabled(e.target.checked)}
                  />
                </label>
                <label className="flex items-center justify-between">
                  <span>True OLED Black Mode (#000000)</span>
                  <input
                    type="checkbox"
                    checked={oledBlackMode}
                    onChange={(e) => setOledBlackMode(e.target.checked)}
                  />
                </label>
              </div>

              <CustomWallpaperSection compact />

              {/* Downloaded Songs List + Batch / Failed Status */}
              <div>
                <div className="mb-2 flex items-center justify-between gap-2">
                  <h3 className="text-base font-bold">
                    Downloaded songs{' '}
                    <span className="text-muted-foreground font-mono text-[11px]">
                      {downloadedCount}
                    </span>
                  </h3>
                  {downloadedCount > 0 && (
                    <button
                      onClick={() => {
                        haptic('medium');
                        setClearDownloadsOpen(true);
                      }}
                      className="text-accent-red inline-flex min-h-10 shrink-0 items-center gap-1 text-[11px] font-bold active:scale-95"
                    >
                      <Trash2 size={12} /> Clear all
                    </button>
                  )}
                </div>

                {activeDownloads.length > 0 && (
                  <div className="border-border/60 mb-2 flex items-center gap-2 rounded-lg border px-3 py-2.5 text-[11px] font-semibold">
                    <Loader2 size={13} className="animate-spin" />
                    <div className="min-w-0 flex-1">
                      <div>
                        {activePhase}
                        {activeProgress != null ? ` ${activeProgress}%` : ''}{' '}
                        {batchProgress
                          ? `(${batchProgress.completed}/${batchProgress.total})`
                          : `${activeDownloads.length} song${activeDownloads.length === 1 ? '' : 's'}`}
                        ...
                      </div>
                      <div className="truncate font-normal opacity-60">
                        {activeDownloads
                          .slice(0, 2)
                          .map((state) => cleanTitle(state.track.title))
                          .join(' · ')}
                        {activeDownloads.length > 2
                          ? ` · +${activeDownloads.length - 2}`
                          : ''}
                      </div>
                    </div>
                    <button
                      onClick={() => void cancelBatch()}
                      className="border-border shrink-0 rounded-md border px-2 py-1 text-[10px] font-bold active:scale-95"
                    >
                      Cancel
                    </button>
                  </div>
                )}

                {failedDownloads.length > 0 && (
                  <div className="mb-3 space-y-1.5">
                    <h4 className="text-accent-red text-xs font-bold">
                      Needs attention ({failedDownloads.length})
                    </h4>
                    {failedDownloads.map((state) => (
                      <div
                        key={getTrackDownloadKey(state.track)}
                        className="border-border surface-muted flex min-h-[56px] items-center gap-2 rounded-md border-(length:--border-width) px-3 py-2"
                      >
                        <AlertCircle
                          size={16}
                          className="text-accent-red shrink-0"
                        />
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-bold">
                            {cleanTitle(state.track.title)}
                          </div>
                          <div className="truncate text-[10px] opacity-60">
                            {state.error ?? 'Download failed'}
                          </div>
                        </div>
                        <button
                          onClick={() => void retryDownload(state.track)}
                          className="border-border inline-flex min-h-[36px] shrink-0 items-center gap-1 rounded-md border px-2 text-[10px] font-bold active:scale-95"
                        >
                          <RefreshCw size={12} /> Retry
                        </button>
                        <button
                          onClick={() => dismissFailedDownload(state.track)}
                          aria-label="Dismiss failed download"
                          className="flex size-9 shrink-0 items-center justify-center rounded-full opacity-60 active:scale-90"
                        >
                          <X size={14} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                {downloadedCount === 0 ? (
                  <div className="border-border flex flex-col items-center gap-2 rounded-xl border border-dashed p-6 text-center">
                    <FolderDown size={28} className="opacity-40" />
                    <div className="text-xs font-bold">Nothing offline yet</div>
                    <p className="text-[11px] opacity-70">
                      Tap Download on any song, playlist, or the player sheet
                      to save songs for offline playback.
                    </p>
                  </div>
                ) : (
                  <div className="border-border overflow-hidden rounded-md border-(length:--border-width)">
                    {Object.values(downloadedItems).map((item) => {
                      const firstArtist =
                        item.artist.split(',')[0]?.trim() || item.artist;
                      const synthTrack: Track = {
                        title: item.title,
                        artists: [
                          {
                            name: firstArtist,
                            roles: [],
                            source: { provider: 'offline', id: item.key },
                          },
                        ],
                        durationMs: item.durationMs,
                        artwork: item.artworkUrl
                          ? {
                              items: [
                                { url: item.artworkUrl, purpose: 'cover' },
                              ],
                            }
                          : undefined,
                        source: { provider: 'offline', id: item.key },
                      };
                      return (
                        <div
                          key={item.key}
                          className="border-border flex min-h-[56px] items-center gap-3 border-b-(length:--border-width) px-3 py-2 last:border-b-0"
                        >
                          <div className="bg-muted flex size-11 shrink-0 items-center justify-center overflow-hidden rounded-md">
                            {item.artworkUrl ? (
                              <img
                                src={item.artworkUrl}
                                alt=""
                                loading="lazy"
                                decoding="async"
                                className="size-full object-cover"
                              />
                            ) : (
                              <Music2 size={18} className="opacity-60" />
                            )}
                          </div>
                          <button
                            className="min-w-0 flex-1 text-left"
                            onClick={() => {
                              haptic('light');
                              useQueueStore.getState().clearQueue();
                              useQueueStore.getState().addToQueue([synthTrack]);
                              playbackManager.play();
                              setOfflineDrawerOpen(false);
                            }}
                          >
                            <div className="truncate text-sm font-semibold">
                              {cleanTitle(item.title)}
                            </div>
                            <div className="text-muted-foreground/75 mt-0.5 flex min-w-0 items-center gap-1.5 text-[11px]">
                              <span className="truncate">{item.artist}</span>
                              {item.container ? (
                                <>
                                  <span className="opacity-40">·</span>
                                  <span className="shrink-0">
                                    {item.container.toUpperCase()}
                                  </span>
                                </>
                              ) : null}
                              {item.durationMs ? (
                                <>
                                  <span className="opacity-40">·</span>
                                  <span className="shrink-0 font-mono tabular-nums">
                                    {formatSeconds(item.durationMs / 1000)}
                                  </span>
                                </>
                              ) : null}
                            </div>
                          </button>
                          <button
                            className="text-accent-red relative flex size-11 shrink-0 items-center justify-center rounded-full after:absolute after:-inset-1 after:rounded-full after:content-[''] active:scale-90"
                            onClick={() => void removeDownload(synthTrack)}
                            aria-label="Remove download"
                          >
                            <Trash2 size={15} />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Full-Screen Now Playing Sheet */}
      {nowPlayingOpen && (
        <div
          className="animate-in slide-in-from-bottom-6 fixed inset-0 z-50 flex flex-col overflow-hidden pt-[max(0.5rem,env(safe-area-inset-top))] pb-[max(2rem,env(safe-area-inset-bottom))] duration-200 select-none"
          style={
            customWallpaperEnabled && customWallpaperImageDataUrl
              ? {
                  backgroundImage: `linear-gradient(rgba(0, 0, 0, ${Math.max(0.35, customWallpaperDim)}), rgba(0, 0, 0, ${Math.max(0.5, customWallpaperDim)})), url("${customWallpaperImageDataUrl.replace(/["\\\r\n]/g, '')}")`,
                  backgroundSize: 'cover',
                  backgroundPosition: 'center',
                  backgroundColor: '#000000',
                  color: '#ffffff',
                }
              : {
                  backgroundImage:
                    !oledBlackMode && artworkPlayerTheme
                      ? `radial-gradient(circle at 50% 18%, ${dominantColor}66 0%, var(--background) 75%)`
                      : undefined,
                  backgroundColor: oledBlackMode
                    ? '#000000'
                    : 'var(--background)',
                  color: oledBlackMode ? '#ffffff' : 'var(--foreground)',
                }
          }
        >
          {/* Drag Handle */}
          <div
            className="flex flex-col items-center pt-2 pb-1"
            onTouchStart={(e) => {
              const t = e.touches[0];
              sheetTouchStartRef.current = { x: t.clientX, y: t.clientY };
            }}
            onTouchEnd={(e) => {
              if (!sheetTouchStartRef.current) {
                return;
              }
              const dy =
                e.changedTouches[0].clientY - sheetTouchStartRef.current.y;
              sheetTouchStartRef.current = null;
              if (dy > 45) {
                haptic('light');
                setNowPlayingOpen(false);
              }
            }}
          >
            <div className="h-1 w-9 rounded-full bg-current/25" />
          </div>

          <div className="mx-auto flex w-full max-w-[560px] items-center justify-between px-4 pb-3">
            <button
              className="relative flex size-10 items-center justify-center rounded-full text-current/80 transition after:absolute after:-inset-1 after:rounded-full after:content-[''] active:scale-90 active:bg-white/10"
              onClick={() => {
                haptic('light');
                setNowPlayingOpen(false);
              }}
              aria-label="Dismiss Now Playing"
            >
              <ChevronDown size={24} />
            </button>

            <div
              className="surface-muted mx-2 flex min-w-0 flex-1 items-center rounded-full p-1"
              role="tablist"
              aria-label="Now playing sections"
            >
              {(
                [
                  ['player', 'Player'],
                  ['lyrics', 'Lyrics'],
                  ['dsp', 'EQ'],
                  ['queue', 'Queue'],
                ] as const
              ).map(([tabKey, label]) => (
                <button
                  key={tabKey}
                  role="tab"
                  aria-selected={nowPlayingTab === tabKey}
                  className={`flex min-h-[40px] flex-1 cursor-pointer items-center justify-center rounded-full text-[12px] font-semibold transition-none ${
                    nowPlayingTab === tabKey
                      ? 'bg-primary text-primary-foreground shadow-sm'
                      : ''
                  }`}
                  onClick={() => {
                    haptic('light');
                    setNowPlayingTab(tabKey);
                  }}
                >
                  {label}
                  {tabKey === 'queue' && queueItems.length > 0 ? (
                    <span className="ml-1 text-[10px] opacity-70">
                      {queueItems.length}
                    </span>
                  ) : null}
                </button>
              ))}
            </div>

            <button
              className={`relative flex h-10 min-w-10 items-center justify-center gap-1 rounded-full px-2 text-[12px] font-medium transition after:absolute after:-inset-1 after:rounded-full after:content-[''] active:scale-90 ${
                sleepRemainingMin
                  ? 'bg-primary/90 text-primary-foreground'
                  : 'text-current/80 active:bg-white/10'
              }`}
              onClick={handleCycleSleepTimer}
              title="Sleep Timer"
              aria-label="Sleep Timer"
            >
              <Moon size={18} />
              {sleepRemainingMin ? <span>{sleepRemainingMin}m</span> : null}
            </button>
          </div>

          {/* TAB 1: PLAYER */}
          {nowPlayingTab === 'player' && (
            <div className="mx-auto flex w-full max-w-[560px] flex-1 flex-col justify-between overflow-y-auto px-[clamp(16px,5vw,28px)] py-2">
              <div
                className="flex flex-col items-center pt-1"
                onTouchStart={(e) => {
                  const t = e.touches[0];
                  sheetTouchStartRef.current = { x: t.clientX, y: t.clientY };
                }}
                onTouchEnd={(e) => {
                  if (!sheetTouchStartRef.current) {
                    return;
                  }
                  const t = e.changedTouches[0];
                  const dx = t.clientX - sheetTouchStartRef.current.x;
                  const dy = t.clientY - sheetTouchStartRef.current.y;
                  sheetTouchStartRef.current = null;
                  if (Math.abs(dx) > 65 && Math.abs(dx) > Math.abs(dy)) {
                    haptic('medium');
                    if (dx < 0) {
                      goToNext();
                    } else {
                      goToPrevious();
                    }
                  } else if (dy > 80 && Math.abs(dy) > Math.abs(dx)) {
                    haptic('light');
                    setNowPlayingOpen(false);
                  }
                }}
              >
                <div className="relative w-full max-w-[min(74vw,38vh,380px)] sm:max-w-[min(56vw,38vh,400px)]">
                  <div
                    onClick={handleArtTap}
                    className={`border-border shadow-shadow relative aspect-square w-full overflow-hidden border-(length:--border-width) transition-all duration-300 ${
                      vinylMode ? 'rounded-full' : 'rounded-md'
                    } ${isPlaying ? 'scale-100' : 'scale-[0.97]'}`}
                  >
                    <div
                      className={`size-full ${
                        vinylMode && isPlaying ? 'nuclear-vinyl-spin' : ''
                      }`}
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
                    {heartBurstKey > 0 && (
                      <div
                        key={heartBurstKey}
                        className="nuclear-heart-burst pointer-events-none absolute inset-0 flex items-center justify-center"
                      >
                        <Heart
                          size={76}
                          fill="currentColor"
                          className="text-accent-red drop-shadow-lg"
                        />
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      haptic('light');
                      setVinylMode((v) => !v);
                    }}
                    className={`absolute -right-2 -bottom-2 flex size-9 items-center justify-center rounded-full border border-white/20 shadow-lg transition-transform active:scale-90 ${
                      vinylMode
                        ? 'bg-primary text-primary-foreground'
                        : 'bg-black/60 text-white'
                    }`}
                    title={
                      vinylMode ? 'Switch to Cover Art' : 'Spinning Vinyl Mode'
                    }
                    aria-label="Toggle Vinyl Mode"
                  >
                    <Disc
                      size={16}
                      className={vinylMode && isPlaying ? 'animate-spin' : ''}
                    />
                  </button>
                </div>

                {visualizerEnabled && (
                  <div className="mt-3 w-full">
                    <BeatVisualizer
                      playing={isPlaying}
                      color={dominantColor}
                    />
                  </div>
                )}

                {/* Compact Stream / Verification / Speed Status Chips */}
                <div className="mt-2.5 flex flex-wrap items-center justify-center gap-1.5 text-[10px] font-bold">
                  {streamVerification.isVisible && (
                    <button
                      type="button"
                      disabled={
                        streamVerification.isBusy ||
                        streamVerification.isDisabled ||
                        streamVerification.status === 'loading'
                      }
                      onClick={() => {
                        haptic('medium');
                        if (streamVerification.status === 'verifiedByUser') {
                          void streamVerification.onUnverify();
                        } else {
                          void streamVerification.onVerify();
                        }
                      }}
                      className={`rounded-full border px-2.5 py-0.5 transition active:scale-95 disabled:opacity-50 ${
                        streamVerification.status === 'verifiedByUser' ||
                        streamVerification.status === 'verified'
                          ? 'border-emerald-400/40 bg-emerald-500/20 text-emerald-300'
                          : streamVerification.status === 'weaklyVerified'
                            ? 'border-amber-400/40 bg-amber-500/20 text-amber-300'
                            : 'border-border surface-muted'
                      }`}
                    >
                      {streamVerification.isBusy
                        ? 'Saving...'
                        : streamVerification.status === 'verifiedByUser'
                          ? 'Verified ✓'
                          : streamVerification.status === 'verified'
                            ? 'Verified · Verify'
                            : streamVerification.status === 'weaklyVerified'
                              ? 'Weak · Verify'
                              : 'Verify Track'}
                    </button>
                  )}
                  {isTrackDownloaded && (
                    <span className="rounded-full bg-emerald-500/20 px-2.5 py-0.5 text-emerald-300">
                      Offline Ready
                    </span>
                  )}
                  {sponsorBlockEnabled && (
                    <span className="rounded-full bg-amber-500/20 px-2.5 py-0.5 text-amber-300">
                      SponsorBlock
                    </span>
                  )}
                  {isNextPreResolved && (
                    <span className="rounded-full bg-cyan-500/20 px-2.5 py-0.5 text-cyan-300">
                      Next Ready
                    </span>
                  )}
                  {playbackSpeed !== 1 && (
                    <span className="rounded-full bg-purple-500/20 px-2.5 py-0.5 text-purple-300">
                      {playbackSpeed}x {!preservePitch ? '(Pitch)' : ''}
                    </span>
                  )}
                </div>
              </div>

              {/* Title, Artist & Actions */}
              <div className="mt-3 space-y-4">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <button
                      className="block w-full text-left"
                      onClick={() => {
                        const album = track?.album;
                        if (album?.source?.provider && album?.source?.id) {
                          setNowPlayingOpen(false);
                          void navigate({
                            to: '/album/$providerId/$albumId',
                            params: {
                              providerId: album.source.provider,
                              albumId: album.source.id,
                            },
                          });
                        }
                      }}
                    >
                      <MarqueeText
                        as="h2"
                        className="text-[clamp(18px,5vw,24px)] leading-tight font-bold tracking-tight"
                        data-testid="mobile-now-playing-title"
                      >
                        {track?.title ?? 'No Track Playing'}
                      </MarqueeText>
                    </button>
                    <button
                      className="mt-0.5 block w-full truncate text-left text-[clamp(13px,3.5vw,15px)] text-current/70 hover:underline"
                      onClick={() => {
                        const artistSource = track?.artists?.[0]?.source;
                        if (artistSource?.provider && artistSource?.id) {
                          setNowPlayingOpen(false);
                          void navigate({
                            to: '/artist/$providerId/$artistId',
                            params: {
                              providerId: artistSource.provider,
                              artistId: artistSource.id,
                            },
                          });
                        } else if (artistName) {
                          setNowPlayingOpen(false);
                          void navigate({
                            to: '/search',
                            search: { q: artistName },
                          });
                        }
                      }}
                    >
                      {artistName}
                    </button>
                    {track && currentItem && (
                      <div className="mt-1 flex min-h-5 items-center gap-1.5 text-xs text-current/60">
                        {isTrackDownloaded &&
                        !isOfflineBypassed(currentItem.id) ? (
                          <span>Offline file</span>
                        ) : (track.streamCandidates?.length ?? 0) > 0 ? (
                          <button
                            type="button"
                            onClick={() => {
                              haptic('light');
                              setStreamPickerOpen(true);
                            }}
                            className="relative flex items-center gap-1 font-medium hover:underline after:absolute after:-inset-x-2 after:-inset-y-2 after:content-['']"
                          >
                            {track.source.provider === 'local'
                              ? 'Local file'
                              : `${track.source.provider} (${track.streamCandidates?.length ?? 0})`}
                            <ChevronDown size={12} />
                          </button>
                        ) : (
                          <span>
                            {track.source.provider === 'local'
                              ? 'Local file'
                              : track.source.provider}
                          </span>
                        )}
                      </div>
                    )}
                  </div>

                  {track && (
                    <div className="flex shrink-0 items-center gap-0.5">
                      {p2pPeerAddress.trim() && (
                        <button
                          className="flex size-10 items-center justify-center rounded-full text-current/80 transition active:scale-90 active:bg-white/10"
                          onClick={() => {
                            haptic('medium');
                            void sendHandoffToPeer();
                          }}
                          aria-label="Handoff to Paired Device"
                          title="Handoff to Paired Device"
                        >
                          <Send size={17} />
                        </button>
                      )}
                      <button
                        className="flex size-10 items-center justify-center rounded-full text-current/80 transition active:scale-90 active:bg-white/10"
                        onClick={() => {
                          haptic('medium');
                          void shareTrack(track);
                        }}
                        aria-label="Share Song"
                        title="Share Song"
                      >
                        <Share2 size={18} />
                      </button>
                      <button
                        className="flex size-10 items-center justify-center rounded-full text-current/80 transition active:scale-90 active:bg-white/10"
                        onClick={() => {
                          haptic('medium');
                          const seekNow = useSoundStore.getState().seek;
                          const { current } = getActiveLyricLine(
                            syncedLyrics,
                            seekNow,
                          );
                          void shareTrackVibeCard({
                            title: track.title,
                            artist: artistName,
                            coverUrl,
                            dominantColor,
                            lyricLine: current?.text,
                          });
                        }}
                        aria-label="Share Vibe Card"
                        title="Share Vibe Card"
                      >
                        <Sparkles size={17} />
                      </button>
                      <button
                        className="flex size-10 items-center justify-center rounded-full transition active:scale-90 active:bg-white/10"
                        onClick={() => {
                          haptic('medium');
                          trackActions.toggleFavorite(track);
                          if (!isTrackFavorite) {
                            setHeartBurstKey((k) => k + 1);
                          }
                        }}
                        aria-label="Favorite"
                        aria-pressed={isTrackFavorite}
                      >
                        <Heart
                          size={20}
                          fill={isTrackFavorite ? 'currentColor' : 'none'}
                          className={
                            isTrackFavorite
                              ? 'text-accent-red'
                              : 'text-current/80'
                          }
                        />
                      </button>
                      {track.source.provider !== 'local' && (
                        <button
                          className="flex size-10 items-center justify-center rounded-full text-current/80 transition active:scale-90 active:bg-white/10"
                          onClick={() => {
                            haptic('light');
                            if (isTrackDownloading) {
                              return;
                            }
                            if (isTrackDownloaded) {
                              void removeDownload(track);
                            } else {
                              void downloadTrack(track);
                            }
                          }}
                          aria-label={
                            isTrackDownloaded ? 'Remove download' : 'Download'
                          }
                          aria-pressed={isTrackDownloaded}
                        >
                          {isTrackDownloading ? (
                            <Loader2 size={19} className="animate-spin" />
                          ) : isTrackDownloaded ? (
                            <Check size={19} className="text-accent-green" />
                          ) : (
                            <Download size={19} />
                          )}
                        </button>
                      )}
                    </div>
                  )}
                </div>

                <NowPlayingSeekBar trackId={currentItem?.id} />

                {track && <LoopAndBookmarkControls track={track} dlKey={dlKey} />}

                {/* Primary Playback Transport Controls */}
                <div className="flex items-center justify-between px-1 pb-1">
                  <button
                    className={`flex size-11 items-center justify-center rounded-full transition active:scale-90 ${
                      shuffleEnabled ? 'text-primary' : 'text-current/60'
                    }`}
                    onClick={handleToggleShuffle}
                    aria-label="Shuffle"
                  >
                    <Shuffle size={20} />
                  </button>

                  <button
                    className="flex size-11 items-center justify-center rounded-full text-current transition active:scale-90"
                    onClick={() => {
                      haptic('medium');
                      if (useSoundStore.getState().seek > 3) {
                        useSoundStore.getState().seekTo(0);
                      } else {
                        goToPrevious();
                      }
                    }}
                    aria-label="Previous"
                  >
                    <SkipBack size={26} fill="currentColor" strokeWidth={2} />
                  </button>

                  <button
                    className="shadow-shadow flex size-[clamp(56px,15vw,66px)] items-center justify-center rounded-full bg-white text-black transition active:scale-95"
                    onClick={() => {
                      haptic('medium');
                      playbackManager.toggle();
                    }}
                    aria-label="Play/Pause"
                  >
                    {isPlaying ? (
                      <Pause size={28} fill="currentColor" strokeWidth={0} />
                    ) : (
                      <Play
                        size={28}
                        fill="currentColor"
                        strokeWidth={0}
                        className="ml-0.5"
                      />
                    )}
                  </button>

                  <button
                    className="flex size-11 items-center justify-center rounded-full text-current transition active:scale-90"
                    onClick={() => {
                      haptic('medium');
                      goToNext();
                    }}
                    aria-label="Next"
                  >
                    <SkipForward
                      size={26}
                      fill="currentColor"
                      strokeWidth={2}
                    />
                  </button>

                  <button
                    className={`flex size-11 items-center justify-center rounded-full transition active:scale-90 ${
                      repeatMode && repeatMode !== 'off'
                        ? 'text-primary'
                        : 'text-current/60'
                    }`}
                    onClick={handleToggleRepeat}
                    aria-label="Repeat"
                  >
                    {repeatMode === 'one' ? (
                      <Repeat1 size={20} />
                    ) : (
                      <Repeat size={20} />
                    )}
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* TAB 2: SYNCED LYRICS + KARAOKE MODE */}
          {nowPlayingTab === 'lyrics' && (
            <div className="mx-auto w-full max-w-[560px] flex-1 overflow-y-auto px-[clamp(16px,5vw,24px)] py-3">
              <div className="mb-3 flex items-center justify-between gap-2">
                <span className="text-[11px] opacity-65">
                  Tap any line to seek
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={() => {
                      haptic('medium');
                      const nextEnabled = !karaokeEnabled;
                      setKaraokeEnabled(nextEnabled);
                      toast.info(
                        nextEnabled
                          ? karaokeMode === 'ai'
                            ? 'AI Karaoke ON (Instant DSP active while preparing)'
                            : 'Karaoke Vocal Remover ON'
                          : 'Karaoke OFF',
                      );
                    }}
                    className={`flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-bold transition active:scale-95 ${
                      karaokeEnabled
                        ? 'bg-primary text-primary-foreground shadow'
                        : 'surface-muted opacity-85'
                    }`}
                  >
                    {karaokeEnabled &&
                    karaokeMode === 'ai' &&
                    !isAiInstrumentalUrl(srcUrl) &&
                    karaokeAiStage !== 'idle' &&
                    karaokeAiStage !== 'error' ? (
                      <Loader2 size={13} className="animate-spin" />
                    ) : (
                      <MicVocal size={13} />
                    )}
                    <span>
                      {!karaokeEnabled
                        ? 'Karaoke Mode'
                        : isAiInstrumentalUrl(srcUrl)
                          ? 'AI Karaoke ON'
                          : karaokeMode === 'ai' &&
                              karaokeAiStage !== 'idle' &&
                              karaokeAiStage !== 'error'
                            ? `AI Karaoke ${karaokeAiPercent}%`
                            : 'Karaoke ON'}
                    </span>
                  </button>
                  {karaokeEnabled && (
                    <button
                      onClick={() => {
                        haptic('light');
                        setKaraokeMode(
                          karaokeMode === 'ai' ? 'realtime' : 'ai',
                        );
                      }}
                      className="surface-muted rounded-full px-2.5 py-1 text-[10px] font-extrabold"
                    >
                      {karaokeMode === 'ai' ? 'AI' : 'DSP'}
                    </button>
                  )}
                </div>
              </div>

              {lyricsLoading ? (
                <div className="flex h-full flex-col items-center justify-center gap-2 opacity-75">
                  <Loader2 size={26} className="animate-spin" />
                  <span className="text-sm">Fetching synced lyrics...</span>
                </div>
              ) : syncedLyrics.length > 0 ? (
                <SyncedLyricsList
                  lines={syncedLyrics}
                  track={track}
                  artistName={artistName}
                  coverUrl={coverUrl}
                  dominantColor={dominantColor}
                />
              ) : plainLyrics ? (
                <pre className="font-sans text-lg leading-relaxed whitespace-pre-wrap opacity-90">
                  {plainLyrics}
                </pre>
              ) : (
                <div className="flex h-full flex-col items-center justify-center text-center opacity-70">
                  <MicVocal size={42} className="mb-2 opacity-50" />
                  <p className="text-sm font-bold">
                    {track ? 'No lyrics for this track' : 'Nothing is playing'}
                  </p>
                  <p className="text-xs opacity-75">
                    {track
                      ? 'The lyrics sources did not return a result.'
                      : 'Play a song to pull synced lyrics automatically.'}
                  </p>
                </div>
              )}
            </div>
          )}

          {/* TAB 3: SOUND ENGINE & DSP */}
          {nowPlayingTab === 'dsp' && (
            <div className="mx-auto w-full max-w-[560px] flex-1 overflow-y-auto px-[clamp(16px,5vw,24px)] py-3 [scrollbar-color:rgba(255,255,255,0.22)_transparent] [scrollbar-width:thin]">
              <div className="mb-3 grid grid-cols-1 gap-2 sm:grid-cols-2">
                <label className="surface-card border-border/80 flex items-center justify-between rounded-lg border px-3 py-2 text-xs font-semibold">
                  <span>Artwork glow player theme</span>
                  <input
                    type="checkbox"
                    checked={artworkPlayerTheme}
                    onChange={(e) => setArtworkPlayerTheme(e.target.checked)}
                  />
                </label>
                <label className="surface-card border-border/80 flex items-center justify-between rounded-lg border px-3 py-2 text-xs font-semibold">
                  <span>True OLED Black (#000000)</span>
                  <input
                    type="checkbox"
                    checked={oledBlackMode}
                    onChange={(e) => setOledBlackMode(e.target.checked)}
                  />
                </label>
              </div>
              <AudioDspPanel showMobileOnlyControls />
            </div>
          )}

          {/* TAB 4: UP NEXT QUEUE */}
          {nowPlayingTab === 'queue' && (
            <div className="mx-auto flex w-full max-w-[560px] flex-1 flex-col overflow-hidden px-[clamp(16px,5vw,24px)] py-2">
              <div className="mb-2 flex items-center justify-between gap-1.5">
                <button
                  className="surface-muted flex h-10 items-center gap-1 rounded-lg px-2.5 text-xs font-bold active:scale-95"
                  onClick={() => {
                    haptic('light');
                    shuffleRemainingQueue();
                  }}
                >
                  <Shuffle size={13} /> Shuffle
                </button>
                <button
                  className="surface-muted flex h-10 items-center gap-1 rounded-lg px-2.5 text-xs font-bold active:scale-95"
                  onClick={() => {
                    haptic('heavy');
                    void spinForgottenGem();
                  }}
                >
                  <Dices size={13} /> Gem
                </button>
                <button
                  className="surface-muted flex h-10 items-center gap-1 rounded-lg px-2.5 text-xs font-bold active:scale-95"
                  onClick={() =>
                    void downloadTracks(queueItems.map((i) => i.track))
                  }
                >
                  <Download size={13} /> Save ({queueItems.length})
                </button>
                <button
                  className="surface-muted flex h-10 min-w-[40px] items-center justify-center rounded-lg px-2.5 text-xs font-bold active:scale-95"
                  onClick={clearQueue}
                  aria-label="Clear queue"
                >
                  <Trash2 size={13} />
                </button>
              </div>

              <div className="flex-1 space-y-1.5 overflow-y-auto pb-4">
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
                      className={`flex min-h-[52px] cursor-pointer items-center justify-between rounded-xl px-3.5 py-2.5 transition-colors ${
                        isCurrent
                          ? 'bg-primary/15 font-semibold'
                          : 'surface-card hover:opacity-90'
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 truncate text-[14px]">
                          {isCurrent ? (
                            <span className="text-primary shrink-0">
                              <EqualizerBars playing={isPlaying} />
                            </span>
                          ) : (
                            <span className="w-4 shrink-0 text-center text-[12px] text-current/45 tabular-nums">
                              {idx + 1}
                            </span>
                          )}
                          <span
                            className={`truncate ${isCurrent ? 'text-primary' : ''}`}
                          >
                            {cleanTitle(item.track.title)}
                          </span>
                        </div>
                        <div className="mt-0.5 truncate pl-6 text-[12px] text-current/60">
                          {item.track.artists?.map((a) => a.name).join(', ')}
                        </div>
                      </div>
                      <div className="ml-3 flex shrink-0 items-center gap-1.5 text-[11px]">
                        {isDl && (
                          <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-emerald-400">
                            Offline
                          </span>
                        )}
                        {!isDl && isPre && (
                          <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-amber-400">
                            Ready
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>

              <div className="surface-card mt-1 shrink-0 rounded-xl">
                <ConnectedStreamVerification />
              </div>
            </div>
          )}
        </div>
      )}

      {/* Multi-Source Stream Switcher Sheet */}
      {streamPickerOpen && track && currentItem && (
        <div
          className="fixed inset-0 z-[60] flex flex-col justify-end bg-black/60"
          onClick={() => setStreamPickerOpen(false)}
        >
          <div
            className="animate-in slide-in-from-bottom-6 border-border flex max-h-[75dvh] flex-col rounded-t-2xl border-t pb-[max(1rem,env(safe-area-inset-bottom))] duration-200"
            style={{
              backgroundColor: oledBlackMode ? '#09090b' : 'var(--background)',
              color: 'var(--foreground)',
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="border-border flex items-center justify-between border-b px-4 py-3">
              <div className="min-w-0 flex-1 pr-2">
                <div className="text-sm font-extrabold">
                  Switch Audio Stream
                </div>
                <div className="truncate text-[11px] opacity-70">
                  {cleanTitle(track.title)} · {artistName}
                </div>
              </div>
              <button
                onClick={() => setStreamPickerOpen(false)}
                className="flex min-h-[40px] items-center rounded-md border px-3 text-xs font-bold active:scale-95"
              >
                Close
              </button>
            </div>

            <div className="px-4 pt-3">
              <button
                disabled={searchingAllStreams}
                onClick={() => {
                  haptic('medium');
                  void handleSearchAllStreams(false);
                }}
                className="bg-primary text-primary-foreground flex w-full items-center justify-center gap-2 rounded-xl py-2 text-xs font-extrabold shadow transition active:scale-95 disabled:opacity-60"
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
                    <div className="truncate text-xs font-bold text-emerald-300">
                      Playing Offline Download (Local File)
                    </div>
                    <div className="mt-0.5 text-[10px] opacity-80">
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
                    : 'No cached stream candidates yet. Tap Search All Streaming Sources above!'}
                </div>
              ) : (
                (track.streamCandidates ?? []).map((cand, idx) => {
                  const isActive =
                    idx === 0 &&
                    !cand.failed &&
                    !(isTrackDownloaded && !isOfflineBypassed(currentItem.id));
                  const providerLabel =
                    cand.source?.provider?.replace(/^nuclear:/, '') || 'stream';
                  const mime = cand.stream?.mimeType?.toLowerCase() ?? '';
                  const lossless =
                    mime.includes('flac') ||
                    mime.includes('wav') ||
                    mime.includes('alac');
                  const qualityLabel = [
                    lossless ? 'Lossless' : cand.stream?.codec?.toUpperCase(),
                    cand.stream?.bitrateKbps
                      ? `${cand.stream.bitrateKbps} kbps`
                      : undefined,
                    cand.stream?.qualityLabel,
                  ]
                    .filter(Boolean)
                    .join(' · ');
                  return (
                    <button
                      key={`${cand.source?.provider ?? 'p'}-${cand.id}-${idx}`}
                      onClick={() => {
                        haptic('medium');
                        useQueueStore
                          .getState()
                          .selectCandidate(currentItem.id, cand.id);
                        playbackManager.play();
                        setStreamPickerOpen(false);
                        toast.success(
                          `Switched stream: ${cleanTitle(cand.title) || cand.id}`,
                        );
                      }}
                      className={`flex min-h-11 w-full items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-left transition active:scale-[0.98] ${
                        isActive
                          ? 'bg-primary text-primary-foreground border-transparent font-bold shadow'
                          : 'border-border surface-card'
                      }`}
                    >
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-xs font-bold">
                          {isActive ? '▶ ' : ''}
                          {cleanTitle(cand.title) || cand.id}
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] opacity-80">
                          <span className="surface-muted rounded px-1.5 py-0.5 font-semibold">
                            {providerLabel}
                          </span>
                          {qualityLabel ? (
                            <span className="font-semibold">
                              {qualityLabel}
                            </span>
                          ) : null}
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

      <Dialog.Root
        isOpen={clearDownloadsOpen}
        onClose={() => setClearDownloadsOpen(false)}
      >
        <Dialog.Title>Clear all downloads?</Dialog.Title>
        <Dialog.Description>
          Every downloaded song is removed from this device. You can download
          them again later.
        </Dialog.Description>
        <Dialog.Actions>
          <Dialog.Close>Cancel</Dialog.Close>
          <Button
            intent="danger"
            onClick={() => {
              setClearDownloadsOpen(false);
              void clearAllDownloads();
            }}
          >
            Clear all
          </Button>
        </Dialog.Actions>
      </Dialog.Root>

      <FakeBankModal
        open={fakeBankOpen}
        onClose={() => setFakeBankOpen(false)}
      />
    </>
  );
};
