import {
  CheckIcon,
  DownloadIcon,
  EllipsisVerticalIcon,
  Loader2Icon,
  PlayIcon,
  PlusIcon,
  Share2Icon,
} from 'lucide-react';
import type { FC, ReactNode } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import type { Track } from '@nuclearplayer/model';
import { Button, cn, Popover } from '@nuclearplayer/ui';

import { useIsNarrowScreen } from '../../../hooks/useIsNarrowScreen';
import { useQueueActions } from '../../../hooks/useQueueActions';
import { playbackManager } from '../../../services/playback';
import { sharePlaylist } from '../../../services/shareService';
import {
  getTrackDownloadKey,
  useDownloadStore,
} from '../../../stores/downloadStore';

type PlaylistActionsProps = {
  tracks: Track[];
  shareTitle?: string;
  menuItems?: ReactNode;
  className?: string;
};

export const PlaylistActions: FC<PlaylistActionsProps> = ({
  tracks,
  shareTitle,
  menuItems,
  className,
}) => {
  const { t } = useTranslation('playlists');
  const { addToQueue } = useQueueActions();
  const downloadedItems = useDownloadStore((state) => state.items);
  const isBatchDownloading = useDownloadStore(
    (state) => state.isBatchDownloading,
  );
  const batchProgress = useDownloadStore((state) => state.batchProgress);
  const downloadTracks = useDownloadStore((state) => state.downloadTracks);

  const isNarrow = useIsNarrowScreen();
  const allDownloaded =
    tracks.length > 0 &&
    tracks.every((track) =>
      Boolean(downloadedItems[getTrackDownloadKey(track)]),
    );

  const downloadLabel =
    isBatchDownloading && batchProgress
      ? `${batchProgress.completed}/${batchProgress.total}`
      : allDownloaded
        ? 'Downloaded'
        : 'Download';

  const playButton = (
    <Button
      variant={isNarrow ? 'default' : 'tertiary'}
      className={isNarrow ? 'flex-1 justify-center' : undefined}
      onClick={() => {
        playbackManager.playTracks(tracks);
      }}
      data-testid="play-all-button"
    >
      <PlayIcon size={16} />
      {t('play')}
    </Button>
  );

  const overflowMenu = (
    <Popover
      className="relative"
      panelClassName="surface-background px-0 py-0"
      trigger={
        <Button
          variant="tertiary"
          size="icon"
          aria-label={t('common:actions.moreActions')}
          data-testid="playlist-actions-button"
        >
          <EllipsisVerticalIcon size={16} />
        </Button>
      }
      anchor="bottom start"
    >
      <Popover.Menu>
        <Popover.Item
          icon={<PlusIcon size={16} />}
          onClick={() => {
            addToQueue(tracks);
          }}
          data-testid="add-to-queue-action"
        >
          {t('addToQueue')}
        </Popover.Item>
        {tracks.length > 0 && (!isNarrow || !allDownloaded) && (
          <Popover.Item
            icon={
              isBatchDownloading ? (
                <Loader2Icon size={16} className="animate-spin" />
              ) : (
                <DownloadIcon size={16} />
              )
            }
            onClick={() => {
              void downloadTracks(tracks);
            }}
            data-testid="download-playlist-action"
          >
            {isBatchDownloading && batchProgress
              ? `${batchProgress.completed}/${batchProgress.total}`
              : 'Download All Songs'}
          </Popover.Item>
        )}
        {isNarrow && tracks.length > 0 && (
          <Popover.Item
            icon={<Share2Icon size={16} />}
            onClick={() => {
              void sharePlaylist(shareTitle ?? 'Nuclear Playlist', tracks);
            }}
            data-testid="share-playlist-button"
          >
            Share
          </Popover.Item>
        )}
        {menuItems}
      </Popover.Menu>
    </Popover>
  );

  if (isNarrow) {
    return (
      <div className={cn('flex w-full items-center gap-2', className)}>
        {playButton}
        {overflowMenu}
      </div>
    );
  }

  return (
    <div className={cn('flex flex-wrap items-center gap-2', className)}>
      {playButton}
      {tracks.length > 0 && (
        <Button
          variant="tertiary"
          onClick={() => {
            void downloadTracks(tracks);
          }}
          data-testid="download-all-button"
        >
          {isBatchDownloading ? (
            <Loader2Icon size={16} className="animate-spin" />
          ) : allDownloaded ? (
            <CheckIcon size={16} />
          ) : (
            <DownloadIcon size={16} />
          )}
          {downloadLabel}
        </Button>
      )}
      {tracks.length > 0 && (
        <Button
          variant="tertiary"
          onClick={() => {
            void sharePlaylist(shareTitle ?? 'Nuclear Playlist', tracks);
          }}
          data-testid="share-playlist-button"
        >
          <Share2Icon size={16} />
          Share
        </Button>
      )}
      {overflowMenu}
    </div>
  );
};
