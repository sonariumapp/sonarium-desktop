import isEmpty from 'lodash-es/isEmpty';
import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { pickArtwork } from '@nuclearplayer/model';

import { ConnectedFavoriteButton } from '../../../components/ConnectedFavoriteButton';
import { ErrorState } from '../../../components/ErrorState';
import { useArtistBio } from '../hooks/useArtistBio';
import { ArtistBioHeaderSkeleton } from './ArtistBioHeaderSkeleton';

type ArtistBioHeaderProps = {
  providerId: string;
  artistId: string;
};

export const ArtistBioHeader: FC<ArtistBioHeaderProps> = ({
  providerId,
  artistId,
}) => {
  const { t } = useTranslation('artist');
  const {
    data: artist,
    isLoading,
    isError,
    refetch,
  } = useArtistBio(providerId, artistId);

  if (isLoading) {
    return <ArtistBioHeaderSkeleton />;
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadDetails')}
        onRetry={() => void refetch()}
        size="sm"
        className="m-4"
        data-testid="artist-bio-error"
      />
    );
  }

  if (!artist) {
    return null;
  }

  const cover = pickArtwork(artist.artwork, 'cover', 1200);
  const avatar = pickArtwork(artist.artwork, 'avatar', 300);

  return (
    <div className="border-border surface-card shadow-shadow relative m-3 overflow-hidden rounded-md border-(length:--border-width) p-4 md:m-4 md:p-6">
      {cover && (
        <div className="pointer-events-none absolute inset-0">
          <img
            src={cover.url}
            alt=""
            className="h-full w-full scale-110 object-cover opacity-25 blur-2xl"
          />
          <div className="bg-background/60 absolute inset-0" />
        </div>
      )}
      <ConnectedFavoriteButton
        type="artist"
        source={{ provider: providerId, id: artistId }}
        data={{ name: artist.name, artwork: artist.artwork }}
        className="bg-background border-border absolute top-3 right-3 z-10 rounded-md border-(length:--border-width) md:top-4 md:right-4"
        data-testid="artist-favorite-button"
      />
      <div className="relative flex min-w-0 flex-col gap-4">
        <div className="flex items-center gap-4 md:gap-5">
          {avatar && (
            <img
              className="border-border shadow-shadow h-20 w-20 shrink-0 rounded-full border-(length:--border-width) object-cover md:h-24 md:w-24"
              src={avatar.url}
              alt={`${artist.name} avatar`}
            />
          )}
          <div className="min-w-0 flex-1 pr-10 md:pr-0">
            <h1 className="font-heading text-3xl font-extrabold tracking-tight break-words md:text-5xl">
              {artist.name}
            </h1>
            {artist.disambiguation && (
              <span className="text-card-foreground/60 text-sm">
                {artist.disambiguation}
              </span>
            )}
          </div>
        </div>
        {!isEmpty(artist.tags) && (
          <div className="flex flex-wrap gap-2">
            {artist.tags?.map((tag) => (
              <span
                key={tag}
                className="border-border bg-background/80 rounded-md border px-2 py-0.5 text-sm font-bold"
              >
                {tag}
              </span>
            ))}
          </div>
        )}
        {artist.onTour && (
          <span className="surface-accent-green border-border inline-flex w-fit rounded-md border px-2 py-0.5 text-sm font-bold">
            {t('onTour')}
          </span>
        )}
        {artist.bio && (
          <p className="text-card-foreground/70 line-clamp-4 text-sm leading-relaxed">
            {artist.bio}
          </p>
        )}
      </div>
    </div>
  );
};
