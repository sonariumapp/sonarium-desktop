import {
  AlertTriangle,
  CheckCircle2,
  ImageOff,
  MicVocal,
  Music2,
} from 'lucide-react';
import { useMemo, type FC, type ReactNode } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { pickArtwork, type Track } from '@nuclearplayer/model';
import { ScrollableArea, ViewShell } from '@nuclearplayer/ui';

import { useDownloadStore } from '../../stores/downloadStore';
import { useFavoritesStore } from '../../stores/favoritesStore';
import { usePlaylistStore } from '../../stores/playlistStore';

type HealthIssue = {
  key: string;
  track: Track;
  missingArtwork: boolean;
  missingArtist: boolean;
  missingAlbum: boolean;
  missingDuration: boolean;
};

const trackKey = (track: Track): string =>
  `${track.source.provider}:${track.source.id}:${track.title.toLowerCase()}`;

const collectTracks = (
  favorites: { ref: Track }[],
  downloads: Record<
    string,
    {
      title: string;
      artist: string;
      durationMs?: number;
      provider?: string;
      streamId?: string;
      key: string;
    }
  >,
  playlists: Map<string, { items: { track: Track }[] }>,
): Track[] => {
  const seen = new Set<string>();
  const tracks: Track[] = [];

  const push = (track: Track) => {
    const key = trackKey(track);
    if (seen.has(key)) {
      return;
    }
    seen.add(key);
    tracks.push(track);
  };

  favorites.forEach((entry) => push(entry.ref));
  Object.values(downloads).forEach((entry) => {
    push({
      title: entry.title,
      artists: entry.artist
        ? entry.artist
            .split(',')
            .map((name) => ({ name: name.trim(), roles: ['main'] }))
        : [],
      durationMs: entry.durationMs,
      source: {
        provider: entry.provider || 'download',
        id: entry.streamId || entry.key,
      },
    });
  });
  playlists.forEach((playlist) => {
    playlist.items.forEach((item) => push(item.track));
  });

  return tracks;
};

export const LibraryHealth: FC = () => {
  const { t } = useTranslation('common');
  const favorites = useFavoritesStore((state) => state.tracks);
  const downloads = useDownloadStore((state) => state.items);
  const playlists = usePlaylistStore((state) => state.playlists);

  const { tracks, issues, stats } = useMemo(() => {
    const tracks = collectTracks(favorites, downloads, playlists);
    const issues: HealthIssue[] = [];
    let missingArtwork = 0;
    let missingArtist = 0;
    let missingAlbum = 0;
    let missingDuration = 0;

    for (const track of tracks) {
      const hasArtwork = Boolean(
        pickArtwork(track.artwork, 'thumbnail', 64)?.url,
      );
      const hasArtist = track.artists.some((a) => a.name?.trim());
      const hasAlbum = Boolean(track.album?.title?.trim());
      const hasDuration =
        typeof track.durationMs === 'number' && track.durationMs > 0;
      if (!hasArtwork) {
        missingArtwork++;
      }
      if (!hasArtist) {
        missingArtist++;
      }
      if (!hasAlbum) {
        missingAlbum++;
      }
      if (!hasDuration) {
        missingDuration++;
      }
      if (!hasArtwork || !hasArtist || !hasAlbum || !hasDuration) {
        issues.push({
          key: trackKey(track),
          track,
          missingArtwork: !hasArtwork,
          missingArtist: !hasArtist,
          missingAlbum: !hasAlbum,
          missingDuration: !hasDuration,
        });
      }
    }

    return {
      tracks,
      issues,
      stats: { missingArtwork, missingArtist, missingAlbum, missingDuration },
    };
  }, [favorites, downloads, playlists]);

  return (
    <ViewShell
      title={t('libraryHealth.title', { defaultValue: 'Library health' })}
      data-testid="library-health-view"
    >
      <ScrollableArea className="flex-1 overflow-hidden">
        <div className="space-y-6 p-6">
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <StatCard
              icon={<Music2 size={18} />}
              label={t('libraryHealth.tracksScanned', {
                defaultValue: 'Tracks scanned',
              })}
              value={tracks.length}
            />
            <StatCard
              icon={<ImageOff size={18} />}
              label={t('libraryHealth.missingArtwork', {
                defaultValue: 'Missing artwork',
              })}
              value={stats.missingArtwork}
            />
            <StatCard
              icon={<AlertTriangle size={18} />}
              label={t('libraryHealth.missingMetadata', {
                defaultValue: 'Missing metadata',
              })}
              value={
                stats.missingArtist + stats.missingAlbum + stats.missingDuration
              }
            />
            <StatCard
              icon={<CheckCircle2 size={18} />}
              label={t('libraryHealth.healthy', {
                defaultValue: 'Healthy tracks',
              })}
              value={tracks.length - issues.length}
            />
          </div>

          <div className="text-foreground-secondary flex items-center gap-2 text-sm">
            <MicVocal size={16} />
            <span>
              {t('libraryHealth.lyricsNote', {
                defaultValue:
                  'Lyrics availability is checked when you open the lyrics view; missing lyrics are not stored locally.',
              })}
            </span>
          </div>

          <div>
            <h2 className="text-foreground mb-3 text-sm font-semibold tracking-wide uppercase">
              {t('libraryHealth.issues', { defaultValue: 'Issues' })}
            </h2>
            {issues.length === 0 ? (
              <div className="text-foreground-secondary rounded-md border p-4 text-sm">
                {t('libraryHealth.noIssues', {
                  defaultValue:
                    'No obvious metadata issues found in loaded tracks.',
                })}
              </div>
            ) : (
              <div className="space-y-2">
                {issues.slice(0, 100).map((issue) => (
                  <div
                    key={issue.key}
                    className="border-border bg-surface rounded-md border p-3"
                  >
                    <div className="text-foreground font-medium">
                      {issue.track.title ||
                        t('libraryHealth.unknownTitle', {
                          defaultValue: 'Unknown title',
                        })}
                    </div>
                    <div className="text-foreground-secondary text-sm">
                      {issue.track.artists.map((a) => a.name).join(', ') ||
                        t('libraryHealth.unknownArtist', {
                          defaultValue: 'Unknown artist',
                        })}
                    </div>
                    <div className="mt-2 flex flex-wrap gap-2 text-xs">
                      {issue.missingArtwork && (
                        <Badge
                          label={t('libraryHealth.badgeArtwork', {
                            defaultValue: 'Artwork',
                          })}
                        />
                      )}
                      {issue.missingArtist && (
                        <Badge
                          label={t('libraryHealth.badgeArtist', {
                            defaultValue: 'Artist',
                          })}
                        />
                      )}
                      {issue.missingAlbum && (
                        <Badge
                          label={t('libraryHealth.badgeAlbum', {
                            defaultValue: 'Album',
                          })}
                        />
                      )}
                      {issue.missingDuration && (
                        <Badge
                          label={t('libraryHealth.badgeDuration', {
                            defaultValue: 'Duration',
                          })}
                        />
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </ScrollableArea>
    </ViewShell>
  );
};

const StatCard: FC<{ icon: ReactNode; label: string; value: number }> = ({
  icon,
  label,
  value,
}) => (
  <div className="border-border bg-surface rounded-md border p-4">
    <div className="text-foreground-secondary flex items-center gap-2 text-sm">
      {icon}
      {label}
    </div>
    <div className="text-foreground mt-2 text-2xl font-semibold">{value}</div>
  </div>
);

const Badge: FC<{ label: string }> = ({ label }) => (
  <span className="bg-surface-elevated text-foreground-secondary rounded px-2 py-1">
    {label}
  </span>
);
