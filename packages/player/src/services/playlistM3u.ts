import { v4 as uuidv4 } from 'uuid';

import type { Playlist, PlaylistItem, Track } from '@nuclearplayer/model';

const EXTINF_RE = /^#EXTINF:\s*(-?\d+(?:\.\d+)?)\s*,\s*(.*)$/i;

const parseArtistTitle = (
  value: string,
): { artist: string | undefined; title: string } => {
  const trimmed = value.trim();
  const parts = trimmed.split(' - ');
  if (parts.length >= 2) {
    return {
      artist: parts[0]?.trim() || undefined,
      title: parts.slice(1).join(' - ').trim() || trimmed,
    };
  }
  return { artist: undefined, title: trimmed || 'Unknown Track' };
};

const toLocation = (item: PlaylistItem): string | undefined => {
  const { track } = item;
  return (
    track.localFile?.fileUri ??
    track.source.url ??
    track.streamCandidates?.find((c) => c.stream?.url)?.stream?.url ??
    track.source.id
  );
};

export const parseM3u8 = (
  content: string,
  name = 'Imported playlist',
): Playlist => {
  const lines = content
    .replace(/^\uFEFF/, '')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

  const nowIso = new Date().toISOString();
  const items: PlaylistItem[] = [];
  let pendingDuration: number | undefined;
  let pendingTitle: string | undefined;

  for (const line of lines) {
    if (line.startsWith('#EXTM3U')) {
      continue;
    }

    if (line.startsWith('#PLAYLIST:')) {
      const playlistName = line.slice('#PLAYLIST:'.length).trim();
      if (playlistName) {
        name = playlistName;
      }
      continue;
    }

    const extinf = line.match(EXTINF_RE);
    if (extinf) {
      const seconds = Number(extinf[1]);
      pendingDuration =
        Number.isFinite(seconds) && seconds > 0 ? seconds * 1000 : undefined;
      pendingTitle = extinf[2]?.trim() || undefined;
      continue;
    }

    if (line.startsWith('#')) {
      continue;
    }

    const location = line;
    const { artist, title } = parseArtistTitle(
      pendingTitle ?? location.split(/[\\/]/).pop() ?? 'Unknown Track',
    );

    const track: Track = {
      title,
      artists: artist ? [{ name: artist, roles: ['main'] }] : [],
      durationMs: pendingDuration,
      source: {
        provider: 'm3u8',
        id: location,
        url: /^https?:\/\//i.test(location) ? location : undefined,
      },
      localFile:
        /^https?:\/\//i.test(location) || location.startsWith('nuclear://')
          ? undefined
          : { fileUri: location },
    };

    items.push({
      id: uuidv4(),
      addedAtIso: nowIso,
      track,
    });

    pendingDuration = undefined;
    pendingTitle = undefined;
  }

  return {
    id: uuidv4(),
    name,
    createdAtIso: nowIso,
    lastModifiedIso: nowIso,
    isReadOnly: false,
    items,
  };
};

export const serializeM3u8 = (playlist: Playlist): string => {
  const lines: string[] = ['#EXTM3U', `#PLAYLIST:${playlist.name}`];

  for (const item of playlist.items) {
    const durationSec =
      item.track.durationMs !== undefined
        ? Math.max(-1, Math.round(item.track.durationMs / 1000))
        : -1;
    const artist = item.track.artists.map((a) => a.name).join(', ');
    const title = artist ? `${artist} - ${item.track.title}` : item.track.title;
    const location = toLocation(item) ?? '';

    lines.push(`#EXTINF:${durationSec},${title}`);
    lines.push(location);
  }

  return `${lines.join('\n')}\n`;
};
