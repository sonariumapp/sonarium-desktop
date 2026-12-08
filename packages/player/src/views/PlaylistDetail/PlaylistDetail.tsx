import isEmpty from 'lodash-es/isEmpty';
import { ListMusicIcon } from 'lucide-react';
import type { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { EmptyState, ScrollableArea } from '@nuclearplayer/ui';

import { ConnectedTrackTable } from '../../components/ConnectedTrackTable';
import { useIsNarrowScreen } from '../../hooks/useIsNarrowScreen';
import { PlaylistDetailHeader } from '../Playlists/components/PlaylistDetailHeader';
import { PlaylistAddSongsPanel } from './components/PlaylistAddSongsPanel';
import { PlaylistDetailActions } from './components/PlaylistDetailActions';
import { PlaylistMobileTrackList } from './components/PlaylistMobileTrackList';
import { usePlaylistDetail } from './usePlaylistDetail';
import { usePlaylistEditing } from './usePlaylistEditing';

export const PlaylistDetail: FC = () => {
  const { t } = useTranslation('playlists');
  const { playlistId, playlist, items, tracks, thumbnails } =
    usePlaylistDetail();
  const isNarrow = useIsNarrowScreen();
  const editing = usePlaylistEditing(
    playlistId,
    items,
    Boolean(playlist && !playlist.isReadOnly),
  );

  return (
    <ScrollableArea
      className="surface-background"
      data-testid="playlist-detail-view"
    >
      {playlist && (
        <PlaylistDetailHeader
          playlist={playlist}
          thumbnails={thumbnails}
          className="mx-3 mt-3 md:mx-6 md:mt-6"
        >
          <PlaylistDetailActions
            playlistId={playlistId}
            playlistName={playlist.name}
            tracks={tracks}
          />
        </PlaylistDetailHeader>
      )}
      {editing.isEditable && (
        <PlaylistAddSongsPanel
          playlistId={playlistId}
          existingTracks={tracks}
        />
      )}
      {isEmpty(tracks) ? (
        <EmptyState
          icon={<ListMusicIcon size={48} />}
          title={t('emptyTracks')}
          description={t('emptyTracksDescription')}
          className="flex-1"
        />
      ) : (
        <div className="min-h-[24rem] flex-1 p-2.5 md:p-6">
          {isNarrow ? (
            <PlaylistMobileTrackList
              items={items}
              isEditable={editing.isEditable}
              onRemove={editing.actions?.onRemove}
              onReorder={editing.actions?.onReorder}
            />
          ) : (
            <ConnectedTrackTable
              tracks={tracks}
              getItemId={editing.getItemId}
              features={{ header: true, reorderable: editing.isEditable }}
              display={{
                displayThumbnail: true,
                displayArtist: true,
                displayDuration: tracks.some((t) => t.durationMs != null),
                displayQueueControls: true,
                displayDeleteButton: editing.isEditable,
              }}
              actions={editing.actions}
            />
          )}
        </div>
      )}
    </ScrollableArea>
  );
};
