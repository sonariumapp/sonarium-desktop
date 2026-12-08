import type { DomainMeta } from './meta';

export const HistoryAPIMeta: DomainMeta = {
  description:
    'Access the listening history and stats. Get a plain-text summary (getSummary), paged plays, and top artists, albums, and tracks.',
  methods: {
    getEntries: {
      name: 'getEntries',
      description:
        'Get a page of recorded plays (newest first) with the total play count.',
      params: [{ name: 'page', type: 'HistoryPageRequest' }],
      returns: 'HistoryPage',
    },
    getTopArtists: {
      name: 'getTopArtists',
      description:
        'Get up to limit top artists by listening time in the range, crediting every artist on multi-artist tracks.',
      params: [
        { name: 'range', type: 'HistoryTimeRange' },
        { name: 'limit', type: 'number' },
      ],
      returns: 'TopArtist[]',
    },
    getTopAlbums: {
      name: 'getTopAlbums',
      description:
        'Get up to limit top albums by listening time in the range, grouped by title and primary artist.',
      params: [
        { name: 'range', type: 'HistoryTimeRange' },
        { name: 'limit', type: 'number' },
      ],
      returns: 'TopAlbum[]',
    },
    getTopTracks: {
      name: 'getTopTracks',
      description: 'Get up to limit top tracks by listening time in the range.',
      params: [
        { name: 'range', type: 'HistoryTimeRange' },
        { name: 'limit', type: 'number' },
      ],
      returns: 'TopTrack[]',
    },
    getSummary: {
      name: 'getSummary',
      description:
        'Get a plain-text listening summary for a rolling period ("week", "month", "year" or "all") with total time and top artists, albums and tracks.',
      params: [
        { name: 'period', type: '"week" | "month" | "year" | "all"' },
        { name: 'limit', type: 'number?' },
      ],
      returns: 'string',
    },
  },
};
