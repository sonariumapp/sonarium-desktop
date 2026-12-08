import { Link } from '@tanstack/react-router';
import { Play, Plus } from 'lucide-react';
import { FC, useMemo } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { cleanTitle, pickArtwork } from '@nuclearplayer/model';
import { Button } from '@nuclearplayer/ui';

import { ConnectedFavoriteButton } from '../../../components/ConnectedFavoriteButton';
import { ErrorState } from '../../../components/ErrorState';
import { useQueueActions } from '../../../hooks/useQueueActions';
import { albumToTracks, useAlbumDetails } from '../../../queries/albumDetails';
import { haptic } from '../../../services/androidMediaBridge';
import { playbackManager } from '../../../services/playback';
import { AlbumHeaderSkeleton } from './AlbumHeaderSkeleton';

type AlbumMobileHeaderProps = {
  providerId: string;
  albumId: string;
};

// Phone layout for the album header: the artwork leads because it is the one
// thing a listener recognizes, and the action row gets full-width targets
// instead of desktop's absolute-positioned heart over the text block.
export const AlbumMobileHeader: FC<AlbumMobileHeaderProps> = ({
  providerId,
  albumId,
}) => {
  const { t } = useTranslation('album');
  const { t: tTrackTable } = useTranslation('trackTable');
  const {
    data: album,
    isLoading,
    isError,
    refetch,
  } = useAlbumDetails(providerId, albumId);

  const queueActions = useQueueActions();

  const tracks = useMemo(() => (album ? albumToTracks(album) : []), [album]);

  if (isLoading) {
    return <AlbumHeaderSkeleton />;
  }

  if (isError) {
    return (
      <ErrorState
        message={t('errors.failedToLoadDetails')}
        onRetry={() => void refetch()}
        className="h-100 w-full"
        data-testid="album-mobile-header-error"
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
    <div className="border-border surface-card shadow-shadow mx-3 mt-3 flex flex-col gap-4 rounded-md border-(length:--border-width) p-4">
      {cover && (
        <img
          src={cover.url}
          alt={album.title}
          className="border-border shadow-shadow mx-auto aspect-square w-full max-w-[220px] rounded-md border-(length:--border-width) object-cover select-none"
        />
      )}

      <div className="flex flex-col gap-2">
        <h1 className="font-heading text-3xl font-extrabold tracking-tight break-words">
          {cleanTitle(album.title)}
        </h1>
        <div className="text-card-foreground/60 text-base">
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
        {/* One quiet metadata line instead of three StatChips: buys artwork
            height on phones and keeps the uppercase mono accent. */}
        <div className="text-foreground/60 font-mono text-xs tracking-wide uppercase">
          {releaseYear ? `${releaseYear} · ` : ''}
          {trackCount} {t('tracks')}
        </div>
      </div>

      <div className="flex items-center gap-3">
        <Button
          data-testid="album-play-button"
          className="flex-1 justify-center gap-2"
          onClick={() => {
            haptic('medium');
            playbackManager.playTracks(tracks);
          }}
        >
          <Play size={16} strokeWidth={3} />
          {tTrackTable('playAll')}
        </Button>
        <ConnectedFavoriteButton
          type="album"
          source={{ provider: providerId, id: albumId }}
          data={{ title: album.title, artwork: album.artwork }}
          className="shrink-0"
          data-testid="album-favorite-button"
        />
        <Button
          variant="tertiary"
          size="icon"
          data-testid="add-all-to-queue-button"
          aria-label={tTrackTable('addAllToQueue')}
          onClick={() => {
            haptic('light');
            queueActions.addToQueue(tracks);
          }}
        >
          <Plus size={16} strokeWidth={3} />
        </Button>
      </div>
    </div>
  );
};
