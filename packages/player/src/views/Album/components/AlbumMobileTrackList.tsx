import { EllipsisVertical } from 'lucide-react';
import { FC, useMemo } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { cleanTitle } from '@nuclearplayer/model';
import type { Track } from '@nuclearplayer/model';
import { Button, Skeleton } from '@nuclearplayer/ui';

import { ConnectedTrackContextMenu } from '../../../components/ConnectedTrackContextMenu';
import { ErrorState } from '../../../components/ErrorState';
import { useQueueActions } from '../../../hooks/useQueueActions';
import { useTrackTableLabels } from '../../../hooks/useTrackTableLabels';
import { albumToTracks, useAlbumDetails } from '../../../queries/albumDetails';
import { haptic } from '../../../services/androidMediaBridge';
import { playbackManager } from '../../../services/playback';
import { playbackSettings } from '../../../services/playbackSettings';
import { useQueueStore } from '../../../stores/queue/queueStore';

type AlbumMobileTrackListProps = {
  providerId: string;
  albumId: string;
};

// Local duration formatting, same shape as PlaylistAddSongsPanel: the ui
// package's formatTimeMillis is not exported, and the label is identical.
const formatDuration = (durationMs?: number): string | null => {
  if (!durationMs || !Number.isFinite(durationMs) || durationMs <= 0) {
    return null;
  }
  const totalSec = Math.floor(durationMs / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
};

// Compact phone rows instead of the desktop TrackTable: position, title,
// artist, duration. The favorite heart is not a column; it stays one tap away
// inside the row's context menu, which is the same menu the table uses.
export const AlbumMobileTrackList: FC<AlbumMobileTrackListProps> = ({
  providerId,
  albumId,
}) => {
  const { t } = useTranslation('album');
  const labels = useTrackTableLabels();
  const queueActions = useQueueActions();
  const {
    data: album,
    isLoading,
    isError,
    refetch,
  } = useAlbumDetails(providerId, albumId);

  const tracks = useMemo(() => (album ? albumToTracks(album) : []), [album]);

  if (isLoading) {
    return (
      <div className="flex flex-col gap-1" data-testid="album-tracks-skeleton">
        {Array.from({ length: 8 }, (_, index) => (
          <Skeleton key={index} className="h-11 w-full" />
        ))}
      </div>
    );
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadTracks')}
        onRetry={() => void refetch()}
        size="sm"
        data-testid="album-mobile-tracks-error"
      />
    );
  }

  if (!album) {
    return null;
  }

  const albumHasDuration = tracks.some(
    (track) => track.durationMs != undefined,
  );

  // Same queue semantics as ConnectedTrackTable.onPlayNow: tap a row and the
  // album plays from that track, honoring shuffle like the desktop table does.
  const playFromTrack = (track: Track) => {
    haptic('light');
    const idx = Math.max(0, tracks.indexOf(track));
    const before = tracks.slice(0, idx);
    const fromClicked = tracks.slice(idx);
    queueActions.clearQueue();
    queueActions.addToQueue(fromClicked);
    if (before.length > 0) {
      useQueueStore.getState().addAt(before, 0);
    }
    if (idx > 0 && playbackSettings.shuffleEnabled) {
      useQueueStore.getState().shuffleQueue(false);
    }
    playbackManager.play();
  };

  return (
    <ul
      className="border-border flex flex-col border-(length:--border-width)"
      data-testid="album-mobile-track-list"
    >
      {tracks.map((track, index) => {
        const duration = albumHasDuration
          ? formatDuration(track.durationMs)
          : null;
        return (
          <li
            key={`${track.source.provider}:${track.source.id}`}
            data-testid="track-row"
            className="border-border bg-muted flex items-center gap-3 border-b-(length:--border-width) last:border-b-0"
          >
            <span
              className="text-foreground/50 w-6 shrink-0 text-center font-mono text-xs"
              aria-hidden="true"
            >
              {index + 1}
            </span>
            <button
              className="min-w-0 flex-1 cursor-pointer py-2.5 text-left"
              onClick={() => playFromTrack(track)}
            >
              <div className="truncate text-sm font-semibold">
                {cleanTitle(track.title)}
              </div>
              <div className="text-muted-foreground/75 truncate text-[11px] leading-tight">
                {track.artists.map((artist) => artist.name).join(', ')}
              </div>
            </button>
            {duration && (
              <span className="text-foreground/60 shrink-0 font-mono text-xs">
                {duration}
              </span>
            )}
            <ConnectedTrackContextMenu track={track}>
              <Button
                size="icon-sm"
                variant="text"
                className="opacity-100"
                aria-label={labels.trackOptions}
                data-testid="track-context-menu-button"
              >
                <EllipsisVertical size={16} />
              </Button>
            </ConnectedTrackContextMenu>
          </li>
        );
      })}
    </ul>
  );
};
