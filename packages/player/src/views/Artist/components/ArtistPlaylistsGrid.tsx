import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { pickArtwork } from '@nuclearplayer/model';
import { Card, CardGrid } from '@nuclearplayer/ui';

import { ErrorState } from '../../../components/ErrorState';
import { useNavigateToPlaylist } from '../../../hooks/useNavigateToPlaylist';
import { useArtistPlaylists } from '../hooks/useArtistPlaylists';

type ArtistPlaylistsGridProps = {
  providerId: string;
  artistId: string;
  'data-testid'?: string;
};

export const ArtistPlaylistsGrid: FC<ArtistPlaylistsGridProps> = ({
  providerId,
  artistId,
  'data-testid': dataTestId,
}) => {
  const { t } = useTranslation('artist');
  const navigateToPlaylist = useNavigateToPlaylist();
  const {
    data: playlists,
    isLoading,
    isError,
    refetch,
  } = useArtistPlaylists(providerId, artistId);

  if (isLoading) {
    return (
      <CardGrid.Skeleton
        data-testid={dataTestId ?? 'artist-playlists-skeleton'}
        className="px-4"
      />
    );
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadPlaylists')}
        onRetry={() => void refetch()}
        size="sm"
        data-testid={dataTestId}
      />
    );
  }

  return (
    <CardGrid data-testid={dataTestId} className="px-4">
      {playlists?.map((playlist) => (
        <Card
          key={playlist.source.id}
          title={playlist.name}
          src={pickArtwork(playlist.artwork, 'cover', 300)?.url}
          onClick={
            playlist.source.url
              ? () => navigateToPlaylist(playlist.source.url!)
              : undefined
          }
        />
      ))}
    </CardGrid>
  );
};
