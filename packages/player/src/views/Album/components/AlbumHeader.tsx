import { Link } from '@tanstack/react-router';
import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { cleanTitle, pickArtwork } from '@nuclearplayer/model';
import { StatChip } from '@nuclearplayer/ui';

import { ConnectedFavoriteButton } from '../../../components/ConnectedFavoriteButton';
import { ErrorState } from '../../../components/ErrorState';
import { useAlbumDetails } from '../../../queries/albumDetails';
import { AlbumHeaderSkeleton } from './AlbumHeaderSkeleton';

type AlbumHeaderProps = {
  providerId: string;
  albumId: string;
};

export const AlbumHeader: FC<AlbumHeaderProps> = ({ providerId, albumId }) => {
  const { t } = useTranslation('album');
  const {
    data: album,
    isLoading,
    isError,
    refetch,
  } = useAlbumDetails(providerId, albumId);

  if (isLoading) {
    return <AlbumHeaderSkeleton />;
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadDetails')}
        onRetry={() => void refetch()}
        className="h-100 w-full"
        data-testid="album-header-error"
      />
    );
  }

  if (!album) {
    return null;
  }

  const cover = pickArtwork(album.artwork, 'cover', 600);
  const releaseYear = album.releaseDate
    ? new Date(album.releaseDate.dateIso).getFullYear()
    : undefined;
  const trackCount = album.tracks?.length ?? 0;

  return (
    <div className="border-border surface-card shadow-shadow relative mx-3 mt-3 flex flex-col gap-4 rounded-md border-(length:--border-width) p-4 md:mx-6 md:mt-6 md:flex-row md:gap-6 md:p-6">
      <ConnectedFavoriteButton
        type="album"
        source={{ provider: providerId, id: albumId }}
        data={{ title: album.title, artwork: album.artwork }}
        className="bg-background border-border absolute top-3 right-3 z-10 rounded-md border-(length:--border-width) md:top-4 md:right-4"
        data-testid="album-favorite-button"
      />
      {cover && (
        <img
          src={cover.url}
          alt={album.title}
          className="border-border shadow-shadow h-48 w-48 rounded-md border-(length:--border-width) object-cover select-none md:h-60 md:w-60"
        />
      )}

      <div className="flex min-w-0 flex-1 flex-col gap-4">
        <div className="flex flex-col gap-2 pr-10 md:pr-0">
          <h1 className="font-heading text-3xl font-extrabold tracking-tight break-words md:text-5xl">
            {cleanTitle(album.title)}
          </h1>
          <div className="text-card-foreground/60 block text-base md:text-lg">
            by{' '}
            {album.artists.map((artist, index) => (
              <span key={artist.name}>
                {index > 0 && ', '}
                {artist.source && (
                  <Link
                    to="/artist/$providerId/$artistId"
                    params={{ providerId, artistId: artist.source.id }}
                    className="text-card-foreground hover:underline"
                  >
                    {artist.name}
                  </Link>
                )}
              </span>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap gap-3">
          {album.genres && album.genres.length > 0 && (
            <StatChip value={album.genres.join(', ')} label={t('genre')} />
          )}
          {releaseYear && <StatChip value={releaseYear} label={t('year')} />}
          <StatChip value={trackCount} label={t('tracks')} />
        </div>
      </div>
    </div>
  );
};
