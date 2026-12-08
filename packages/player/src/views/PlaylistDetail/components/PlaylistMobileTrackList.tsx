import { ArrowDown, ArrowUp, EllipsisVertical, Trash2 } from 'lucide-react';
import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { cleanTitle } from '@nuclearplayer/model';
import type { PlaylistItem, Track } from '@nuclearplayer/model';
import { Button, TrackContextMenu } from '@nuclearplayer/ui';

import { ConnectedTrackContextMenu } from '../../../components/ConnectedTrackContextMenu';
import { useQueueActions } from '../../../hooks/useQueueActions';
import { useTrackTableLabels } from '../../../hooks/useTrackTableLabels';
import { haptic } from '../../../services/androidMediaBridge';
import { playbackManager } from '../../../services/playback';
import { playbackSettings } from '../../../services/playbackSettings';
import { useQueueStore } from '../../../stores/queue/queueStore';

type PlaylistMobileTrackListProps = {
  items: PlaylistItem[];
  isEditable: boolean;
  onRemove?: (track: Track, index: number) => void;
  onReorder?: (from: number, to: number) => void;
};

const formatDuration = (durationMs?: number): string | null => {
  if (!durationMs || !Number.isFinite(durationMs) || durationMs <= 0) {
    return null;
  }
  const totalSec = Math.floor(durationMs / 1000);
  return `${Math.floor(totalSec / 60)}:${String(totalSec % 60).padStart(2, '0')}`;
};

export const PlaylistMobileTrackList: FC<PlaylistMobileTrackListProps> = ({
  items,
  isEditable,
  onRemove,
  onReorder,
}) => {
  const { t } = useTranslation('playlists');
  const labels = useTrackTableLabels();
  const queueActions = useQueueActions();
  const tracks = items.map((item) => item.track);

  const playFromTrack = (track: Track) => {
    haptic('light');
    const index = Math.max(0, tracks.indexOf(track));
    const before = tracks.slice(0, index);
    const fromClicked = tracks.slice(index);
    queueActions.clearQueue();
    queueActions.addToQueue(fromClicked);
    if (before.length > 0) {
      useQueueStore.getState().addAt(before, 0);
    }
    if (index > 0 && playbackSettings.shuffleEnabled) {
      useQueueStore.getState().shuffleQueue(false);
    }
    playbackManager.play();
  };

  return (
    <ul
      className="border-border flex flex-col border-(length:--border-width)"
      data-testid="playlist-mobile-track-list"
    >
      {items.map((item, index) => {
        const track = item.track;
        const duration = formatDuration(track.durationMs);
        const artists = track.artists?.map((artist) => artist.name).join(', ');

        return (
          <li
            key={item.id}
            data-testid="track-row"
            className="border-border bg-muted flex min-h-[56px] items-center gap-3 border-b-(length:--border-width) px-3 py-2 last:border-b-0"
          >
            <button
              type="button"
              className="min-w-0 flex-1 cursor-pointer py-0.5 text-left"
              onClick={() => playFromTrack(track)}
            >
              <div className="line-clamp-2 text-[15px] font-semibold">
                {cleanTitle(track.title)}
              </div>
              <div className="text-muted-foreground/75 mt-0.5 flex min-w-0 items-center gap-1.5 text-[11px] leading-tight">
                <span className="text-foreground/50 shrink-0 font-mono tabular-nums">
                  {index + 1}
                </span>
                {artists && (
                  <>
                    <span className="text-foreground/35">·</span>
                    <span className="truncate">{artists}</span>
                  </>
                )}
                {duration && (
                  <>
                    <span className="text-foreground/35 shrink-0">·</span>
                    <span className="text-foreground/60 shrink-0 font-mono tabular-nums">
                      {duration}
                    </span>
                  </>
                )}
              </div>
            </button>
            <ConnectedTrackContextMenu
              track={track}
              extraItems={
                isEditable ? (
                  <>
                    {index > 0 && (
                      <TrackContextMenu.Action
                        icon={<ArrowUp size={16} />}
                        onClick={() => onReorder?.(index, index - 1)}
                      >
                        {t('moveUp')}
                      </TrackContextMenu.Action>
                    )}
                    {index < items.length - 1 && (
                      <TrackContextMenu.Action
                        icon={<ArrowDown size={16} />}
                        onClick={() => onReorder?.(index, index + 1)}
                      >
                        {t('moveDown')}
                      </TrackContextMenu.Action>
                    )}
                    <TrackContextMenu.Action
                      icon={<Trash2 size={16} />}
                      onClick={() => onRemove?.(track, index)}
                    >
                      {labels.remove}
                    </TrackContextMenu.Action>
                  </>
                ) : null
              }
            >
              <Button
                size="icon-sm"
                variant="text"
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
