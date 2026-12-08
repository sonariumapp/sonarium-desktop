import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { TrackTable } from '@nuclearplayer/ui';

import { ConnectedTrackTable } from '../../../components/ConnectedTrackTable';
import { ErrorState } from '../../../components/ErrorState';
import { useArtistTopTracks } from '../../../queries/artistTopTracks';

type ArtistPopularTracksProps = {
  providerId: string;
  artistId: string;
};

export const ArtistPopularTracks: FC<ArtistPopularTracksProps> = ({
  providerId,
  artistId,
}) => {
  const { t } = useTranslation('artist');
  const {
    data: tracks,
    isLoading,
    isError,
    refetch,
  } = useArtistTopTracks(providerId, artistId);

  if (isLoading) {
    return (
      <div className="flex flex-col">
        <h2 className="mb-2 text-lg font-semibold">{t('popularTracks')}</h2>
        <TrackTable.Skeleton
          display={{ displayDuration: false }}
          data-testid="popular-tracks-skeleton"
        />
      </div>
    );
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadPopularTracks')}
        onRetry={() => void refetch()}
        size="sm"
        data-testid="artist-popular-tracks-error"
      />
    );
  }

  return (
    <div className="flex flex-col">
      <h2 className="mb-2 text-lg font-semibold">{t('popularTracks')}</h2>
      <ConnectedTrackTable
        tracks={tracks ?? []}
        features={{ filterable: false, playAll: true, addAllToQueue: true }}
        display={{ displayDuration: false }}
      />
    </div>
  );
};
