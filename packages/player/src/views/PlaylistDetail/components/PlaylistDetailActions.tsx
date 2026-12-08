import { useNavigate } from '@tanstack/react-router';
import { ImageIcon, ListMusic, ShareIcon, Trash2Icon } from 'lucide-react';
import { useState, type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import type { Track } from '@nuclearplayer/model';
import { Popover } from '@nuclearplayer/ui';

import { usePlaylistExport } from '../../../hooks/usePlaylistExport';
import { PlaylistIndexTree } from '../../../stores/PlaylistIndexTree';
import { usePlaylistStore } from '../../../stores/playlistStore';
import { DeletePlaylistDialog } from '../../Playlists/components/DeletePlaylistDialog';
import { PlaylistActions } from '../../Playlists/components/PlaylistActions';
import { PlaylistCoverDialog } from '../../Playlists/components/PlaylistCoverDialog';

type PlaylistDetailActionsProps = {
  playlistId: string;
  playlistName?: string;
  tracks: Track[];
};

export const PlaylistDetailActions: FC<PlaylistDetailActionsProps> = ({
  playlistId,
  playlistName,
  tracks,
}) => {
  const { t } = useTranslation('playlists');
  const navigate = useNavigate();
  const deletePlaylist = usePlaylistStore((state) => state.deletePlaylist);
  const playlist = usePlaylistStore((state) => state.playlists.get(playlistId));
  const [isDeleteDialogOpen, setIsDeleteDialogOpen] = useState(false);
  const [isCoverDialogOpen, setIsCoverDialogOpen] = useState(false);
  const { exportAsJson, exportAsM3u8 } = usePlaylistExport(playlistId);

  const handleDelete = async () => {
    const folder = new PlaylistIndexTree(
      usePlaylistStore.getState().index,
    ).folderOf(playlistId);
    await deletePlaylist(playlistId);
    setIsDeleteDialogOpen(false);
    navigate({ to: '/playlists', search: { folder: folder?.id } });
  };

  return (
    <>
      <PlaylistActions
        tracks={tracks}
        shareTitle={playlistName}
        menuItems={
          <>
            {playlist && !playlist.isReadOnly && (
              <Popover.Item
                icon={<ImageIcon size={16} />}
                onClick={() => setIsCoverDialogOpen(true)}
                data-testid="change-cover-action"
              >
                {t('cover.change')}
              </Popover.Item>
            )}
            <Popover.Item
              icon={<ShareIcon size={16} />}
              onClick={exportAsJson}
              data-testid="export-json-action"
            >
              {t('exportJson')}
            </Popover.Item>
            <Popover.Item
              icon={<ListMusic size={16} />}
              onClick={exportAsM3u8}
              data-testid="export-m3u8-action"
            >
              {t('exportM3u8')}
            </Popover.Item>
            <Popover.Item
              intent="danger"
              icon={<Trash2Icon size={16} />}
              onClick={() => setIsDeleteDialogOpen(true)}
              data-testid="delete-playlist-action"
            >
              {t('delete')}
            </Popover.Item>
          </>
        }
      />
      {playlist && (
        <PlaylistCoverDialog
          playlist={playlist}
          isOpen={isCoverDialogOpen}
          onClose={() => setIsCoverDialogOpen(false)}
        />
      )}
      <DeletePlaylistDialog
        isOpen={isDeleteDialogOpen}
        onClose={() => setIsDeleteDialogOpen(false)}
        onConfirm={handleDelete}
      />
    </>
  );
};
