import { useNavigate } from '@tanstack/react-router';
import { DownloadIcon, EllipsisIcon, Trash2Icon } from 'lucide-react';
import { FC, useState } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, Dialog, Input, Popover, QueuePanel } from '@nuclearplayer/ui';

import { useCurrentQueueItem } from '../hooks/useCurrentQueueItem';
import { useQueue } from '../hooks/useQueue';
import { useQueueActions } from '../hooks/useQueueActions';
import { haptic } from '../services/androidMediaBridge';
import { useDownloadStore } from '../stores/downloadStore';
import { usePlaylistStore } from '../stores/playlistStore';
import { ClearQueueDialog } from './ClearQueueDialog';

type ConnectedQueuePanelProps = {
  isCollapsed?: boolean;
};

export const ConnectedQueuePanel: FC<ConnectedQueuePanelProps> = ({
  isCollapsed = false,
}) => {
  const { t } = useTranslation('queue');
  const queue = useQueue();
  const currentItem = useCurrentQueueItem();
  const actions = useQueueActions();

  const handleSelectItem = (itemId: string) => {
    haptic('light');
    actions.goToId(itemId);
  };

  const handleRemoveItem = (itemId: string) => {
    haptic('medium');
    actions.removeByIds([itemId]);
  };

  return (
    <QueuePanel
      items={queue.items}
      currentItemId={currentItem?.id}
      isCollapsed={isCollapsed}
      reorderable={!isCollapsed}
      onMove={actions.moveBefore}
      onSelectItem={handleSelectItem}
      onRemoveItem={handleRemoveItem}
      onSelectCandidate={actions.selectCandidate}
      labels={{
        emptyTitle: t('empty.title'),
        emptySubtitle: t('empty.subtitle'),
        removeButton: t('actions.remove'),
        playbackError: t('errors.playback'),
        noCandidates: t('candidates.empty'),
        candidateFailed: t('candidates.failed'),
      }}
    />
  );
};

export const QueueHeaderActions: FC = () => {
  const { t } = useTranslation('queue');
  const { t: tPlaylists } = useTranslation('playlists');
  const navigate = useNavigate();
  const queue = useQueue();
  const { clearQueue } = useQueueActions();
  const saveQueueAsPlaylist = usePlaylistStore(
    (state) => state.saveQueueAsPlaylist,
  );
  const downloadTracks = useDownloadStore((state) => state.downloadTracks);

  const [saveDialogOpen, setSaveDialogOpen] = useState(false);
  const [clearDialogOpen, setClearDialogOpen] = useState(false);
  const [playlistName, setPlaylistName] = useState('');

  const handleSaveAsPlaylist = async () => {
    if (!playlistName.trim()) {
      return;
    }
    const playlistId = await saveQueueAsPlaylist(playlistName.trim());
    setSaveDialogOpen(false);
    setPlaylistName('');
    navigate({ to: '/playlists/$playlistId', params: { playlistId } });
  };

  if (queue.items.length === 0) {
    return null;
  }

  return (
    <>
      <Button
        size="icon"
        data-testid="download-queue-button"
        onClick={() => {
          void downloadTracks(queue.items.map((item) => item.track));
        }}
        aria-label="Download Queue"
      >
        <DownloadIcon />
      </Button>
      <Button
        size="icon"
        data-testid="clear-queue-button"
        aria-label={t('actions.clear')}
        onClick={() => setClearDialogOpen(true)}
      >
        <Trash2Icon />
      </Button>
      <Popover
        className="relative"
        trigger={
          <Button size="icon" data-testid="queue-more-button">
            <EllipsisIcon />
          </Button>
        }
        anchor="bottom end"
      >
        <Popover.Menu>
          <Popover.Item
            onClick={() => {
              void downloadTracks(queue.items.map((item) => item.track));
            }}
            data-testid="download-queue-action"
          >
            Download Queue Songs
          </Popover.Item>
          <Popover.Item
            onClick={() => setSaveDialogOpen(true)}
            data-testid="save-queue-as-playlist"
          >
            {t('actions.saveAsPlaylist')}
          </Popover.Item>
        </Popover.Menu>
      </Popover>
      <ClearQueueDialog
        isOpen={clearDialogOpen}
        itemCount={queue.items.length}
        onClose={() => setClearDialogOpen(false)}
        onConfirm={() => {
          setClearDialogOpen(false);
          clearQueue();
        }}
      />
      <Dialog.Root
        isOpen={saveDialogOpen}
        onClose={() => setSaveDialogOpen(false)}
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            handleSaveAsPlaylist();
          }}
        >
          <Dialog.Title>{t('actions.saveAsPlaylist')}</Dialog.Title>
          <div className="mt-4">
            <Input
              label={tPlaylists('name')}
              placeholder={tPlaylists('namePlaceholder')}
              value={playlistName}
              onChange={(event) => setPlaylistName(event.target.value)}
              data-testid="save-queue-playlist-name-input"
              autoFocus
            />
          </div>
          <Dialog.Actions>
            <Dialog.Close>{t('common:actions.cancel')}</Dialog.Close>
            <Button type="submit">{t('common:actions.save')}</Button>
          </Dialog.Actions>
        </form>
      </Dialog.Root>
    </>
  );
};
