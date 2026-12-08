import * as dialog from '@tauri-apps/plugin-dialog';
import * as fs from '@tauri-apps/plugin-fs';
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { vi, type Mock } from 'vitest';

import type { PlaylistItem } from '@nuclearplayer/model';

import { QueueWrapper } from '../../integration-tests/Queue.test-wrapper';
import { providersHost } from '../../services/providersHost';
import { useDownloadStore } from '../../stores/downloadStore';
import { useFavoritesStore } from '../../stores/favoritesStore';
import { usePlaylistStore } from '../../stores/playlistStore';
import { useQueueStore } from '../../stores/queue/queueStore';
import { useSoundStore } from '../../stores/soundStore';
import { useStartupStore } from '../../stores/startupStore';
import { MetadataProviderBuilder } from '../../test/builders/MetadataProviderBuilder';
import { PlaylistBuilder } from '../../test/builders/PlaylistBuilder';
import {
  createMockCandidate,
  createMockStream,
  StreamingProviderBuilder,
} from '../../test/builders/StreamingProviderBuilder';
import { resetInMemoryTauriStore } from '../../test/utils/inMemoryTauriStore';
import { mockUuid } from '../../test/utils/mockUuid';
import { PlaylistDetailWrapper } from './PlaylistDetail.test-wrapper';

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(),
  save: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-fs', () => ({
  readTextFile: vi.fn(),
  writeTextFile: vi.fn(),
}));

const toastError = vi.fn();
const toastSuccess = vi.fn();
vi.mock('sonner', () => ({
  toast: {
    error: (...args: unknown[]) => toastError(...args),
    success: (...args: unknown[]) => toastSuccess(...args),
  },
}));

vi.mock('@tauri-apps/api/core', async () => {
  const { defaultInvokeResult } =
    await import('../../test/utils/defaultInvokeResult');
  return { invoke: vi.fn((cmd: string) => defaultInvokeResult(cmd)) };
});

const defaultPlaylist = () =>
  new PlaylistBuilder()
    .withId('test-playlist')
    .withName('Test Playlist')
    .withTrackNames(['Giant Steps', 'So What']);

describe('PlaylistDetail view', () => {
  beforeEach(() => {
    mockUuid.reset();
    resetInMemoryTauriStore();
    useQueueStore.setState({ items: [], currentIndex: 0 });
    useFavoritesStore.setState({ tracks: [], albums: [], artists: [] });
    useDownloadStore.setState({ items: {}, downloadingKeys: {} });
    useStartupStore.setState({ isStartingUp: false });
    providersHost.clear();
    PlaylistDetailWrapper.seedPlaylist(defaultPlaylist());
    (dialog.save as Mock).mockResolvedValue(null);
    toastError.mockClear();
    toastSuccess.mockClear();
  });

  it('(Snapshot) renders playlist detail with tracks', async () => {
    const { getByTestId } = await PlaylistDetailWrapper.mount('test-playlist');

    expect(getByTestId('player-workspace-main')).toMatchSnapshot();
  });

  it('displays the playlist name', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    expect(PlaylistDetailWrapper.title.display).toHaveTextContent(
      'Test Playlist',
    );
  });

  it('shows read-only badge for external playlists', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('external-playlist')
        .withName('External Playlist')
        .readOnly()
        .withOrigin({ provider: 'example-music', id: 'ext-1' })
        .withTrackNames(['Track A']),
    );

    await PlaylistDetailWrapper.mount('external-playlist');

    expect(PlaylistDetailWrapper.readOnlyBadge).toBeInTheDocument();
  });

  it('shows tooltip on read-only badge hover', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('external-playlist')
        .withName('External Playlist')
        .readOnly()
        .withOrigin({ provider: 'example-music', id: 'ext-1' })
        .withTrackNames(['Track A']),
    );

    await PlaylistDetailWrapper.mount('external-playlist');

    await userEvent.hover(screen.getByTestId('read-only-badge'));

    await vi.waitFor(() => {
      expect(screen.getByRole('tooltip')).toHaveTextContent(
        'This playlist is from example-music and is read-only. Save a local copy to edit it.',
      );
    });
  });

  it('deletes playlist and navigates back to playlists list', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    await PlaylistDetailWrapper.deleteDialog.openFromActions();
    expect(PlaylistDetailWrapper.deleteDialog.isOpen()).toBe(true);

    await PlaylistDetailWrapper.deleteDialog.confirmButton.click();

    await vi.waitFor(() => {
      expect(PlaylistDetailWrapper.playlistsListView).toBeInTheDocument();
    });
  });

  it('adds all tracks to queue and plays', async () => {
    providersHost.register(
      new StreamingProviderBuilder()
        .withSearchForTrack(async (artist: string, title: string) => [
          createMockCandidate(`candidate-${title}`, `${artist} - ${title}`),
        ])
        .build(),
    );

    await PlaylistDetailWrapper.mount('test-playlist');

    await PlaylistDetailWrapper.playButton.click();

    const queueItems = QueueWrapper.getItems();
    expect(queueItems).toHaveLength(2);
    expect(queueItems[0]?.title).toBe('Giant Steps');
    expect(queueItems[1]?.title).toBe('So What');
    await waitFor(() => {
      expect(useSoundStore.getState().status).toBe('playing');
    });
  });

  it('asks the streaming provider for fresh streams even when the playlist contains previously resolved candidates', async () => {
    const staleItem: PlaylistItem = {
      id: 'stale-item-1',
      addedAtIso: new Date().toISOString(),
      track: {
        title: 'Paranoid Android',
        artists: [{ name: 'Radiohead', roles: ['primary'] }],
        source: { provider: 'test', id: 'paranoid-android' },
        streamCandidates: [
          {
            id: 'stale-candidate',
            title: 'Paranoid Android',
            failed: false,
            source: { provider: 'yt', id: 'stale-yt-id' },
            stream: {
              url: 'https://stale.example.com/expired.m4a?token=dead',
              protocol: 'https',
              source: { provider: 'yt', id: 'stale-yt-id' },
            },
            lastResolvedAtIso: new Date(Date.now() - 1000).toISOString(),
          },
        ],
      },
    };

    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('stale-playlist')
        .withName('OK Computer')
        .withItems([staleItem]),
    );

    providersHost.register(
      MetadataProviderBuilder.albumDetailsProvider().build(),
    );
    const searchForTrack = vi.fn(async (artist: string, title: string) => [
      createMockCandidate(`fresh-${title}`, `${artist} - ${title}`),
    ]);
    const getStreamUrl = vi.fn(async (candidateId: string) =>
      createMockStream(candidateId, { mimeType: 'audio/mpeg' }),
    );
    providersHost.register(
      new StreamingProviderBuilder()
        .withSearchForTrack(searchForTrack)
        .withGetStreamUrl(getStreamUrl)
        .build(),
    );

    await PlaylistDetailWrapper.mount('stale-playlist');
    await PlaylistDetailWrapper.playButton.click();

    await waitFor(() => {
      expect(searchForTrack).toHaveBeenCalledWith(
        'Radiohead',
        'Paranoid Android',
        undefined,
      );
    });
    await waitFor(() => {
      expect(getStreamUrl).toHaveBeenCalledWith('fresh-Paranoid Android');
    });
  });

  it('shows empty state when playlist has no tracks', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder().withId('empty-playlist').withName('Empty Playlist'),
    );

    await PlaylistDetailWrapper.mount('empty-playlist');

    expect(PlaylistDetailWrapper.emptyState).toBeInTheDocument();
    expect(PlaylistDetailWrapper.trackTable).not.toBeInTheDocument();
  });

  it('removes a track from the playlist when clicking the delete button', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    expect(PlaylistDetailWrapper.trackTitle('Giant Steps')).toBeInTheDocument();
    expect(PlaylistDetailWrapper.trackTitle('So What')).toBeInTheDocument();
    expect(PlaylistDetailWrapper.removeButtons).toHaveLength(2);

    await PlaylistDetailWrapper.removeTrack('Giant Steps');

    await vi.waitFor(() => {
      expect(
        PlaylistDetailWrapper.trackTitle('Giant Steps'),
      ).not.toBeInTheDocument();
    });
    expect(PlaylistDetailWrapper.trackTitle('So What')).toBeInTheDocument();
  });

  it('does not show remove buttons for read-only playlists', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('readonly-playlist')
        .withName('Read-Only Playlist')
        .readOnly()
        .withOrigin({ provider: 'example-music', id: 'ext-1' })
        .withTrackNames(['Track A', 'Track B']),
    );

    await PlaylistDetailWrapper.mount('readonly-playlist');

    expect(PlaylistDetailWrapper.trackTable).toBeInTheDocument();
    expect(PlaylistDetailWrapper.removeButtons).toHaveLength(0);
  });

  it('enables reorder for editable playlists', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    const rows = screen.getAllByTestId('track-row');
    expect(rows[0]).toHaveAttribute('aria-disabled', 'false');
  });

  it('does not enable reorder for read-only playlists', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('readonly-playlist')
        .withName('Read-Only')
        .readOnly()
        .withOrigin({ provider: 'example-music', id: 'ext-1' })
        .withTrackNames(['Track A', 'Track B']),
    );

    await PlaylistDetailWrapper.mount('readonly-playlist');

    const rows = screen.getAllByTestId('track-row');
    expect(rows[0]).toHaveAttribute('aria-disabled', 'true');
  });

  it('adds all tracks to queue without clearing', async () => {
    useQueueStore.getState().addToQueue([
      {
        title: 'Existing Track',
        artists: [],
        source: { provider: 'test', id: 'existing' },
      },
    ]);

    await PlaylistDetailWrapper.mount('test-playlist');

    await PlaylistDetailWrapper.addToQueueFromActions();

    const queueItems = QueueWrapper.getItems();
    expect(queueItems).toHaveLength(3);
    expect(queueItems[0]?.title).toBe('Existing Track');
    expect(queueItems[1]?.title).toBe('Giant Steps');
    expect(queueItems[2]?.title).toBe('So What');
  });

  it('displays artwork from track thumbnails', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('art-playlist')
        .withName('Playlist With Art')
        .withTrackArtworks([
          'https://example.com/album1.jpg',
          'https://example.com/album2.jpg',
          'https://example.com/album3.jpg',
          'https://example.com/album4.jpg',
        ]),
    );

    await PlaylistDetailWrapper.mount('art-playlist');

    expect(PlaylistDetailWrapper.artworkImages.length).toBeGreaterThan(0);
  });

  it('sets a custom cover from track artwork', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('cover-playlist')
        .withName('Playlist With Cover')
        .withTrackArtworks([
          'https://example.com/cover-one.jpg',
          'https://example.com/cover-two.jpg',
        ]),
    );

    await PlaylistDetailWrapper.mount('cover-playlist');
    await PlaylistDetailWrapper.actionsButton.click();
    await userEvent.click(screen.getByTestId('change-cover-action'));

    const options = await screen.findAllByTestId('playlist-cover-option');
    expect(options).toHaveLength(2);
    await userEvent.click(options[1]!);

    await waitFor(() => {
      expect(
        usePlaylistStore.getState().playlists.get('cover-playlist')?.artwork,
      ).toEqual({
        items: [{ url: 'https://example.com/cover-two.jpg', purpose: 'cover' }],
      });
    });
  });

  it('renames the playlist via the edit button', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    await PlaylistDetailWrapper.title.edit('Renamed Playlist');

    await vi.waitFor(() => {
      expect(PlaylistDetailWrapper.title.display).toHaveTextContent(
        'Renamed Playlist',
      );
    });
  });

  it('does not show edit button for read-only playlists', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      new PlaylistBuilder()
        .withId('readonly-playlist')
        .withName('Read-Only')
        .readOnly()
        .withOrigin({ provider: 'example-music', id: 'ext-1' })
        .withTrackNames(['Track A']),
    );

    await PlaylistDetailWrapper.mount('readonly-playlist');

    expect(PlaylistDetailWrapper.editButton.element).not.toBeInTheDocument();
  });

  it('edits the playlist description', async () => {
    PlaylistDetailWrapper.seedPlaylist(
      defaultPlaylist().withDescription('Old description'),
    );

    await PlaylistDetailWrapper.mount('test-playlist');

    expect(PlaylistDetailWrapper.description.display).toHaveTextContent(
      'Old description',
    );

    await PlaylistDetailWrapper.description.edit('New description');

    await vi.waitFor(() => {
      expect(PlaylistDetailWrapper.description.display).toHaveTextContent(
        'New description',
      );
    });
  });

  it('does not show description when empty', async () => {
    await PlaylistDetailWrapper.mount('test-playlist');

    expect(PlaylistDetailWrapper.description.display).not.toBeInTheDocument();
  });

  describe('JSON export', () => {
    it('exports playlist as JSON file via save dialog', async () => {
      const expectedPath = '/downloads/Test Playlist.json';
      (dialog.save as Mock).mockResolvedValue(expectedPath);

      await PlaylistDetailWrapper.mount('test-playlist');
      await PlaylistDetailWrapper.exportJsonOption.click();

      expect(dialog.save).toHaveBeenCalledWith(
        expect.objectContaining({
          defaultPath: 'Test Playlist.json',
          filters: [{ name: 'JSON Files', extensions: ['json'] }],
        }),
      );

      expect(fs.writeTextFile).toHaveBeenCalledWith(
        expectedPath,
        expect.any(String),
      );

      const writtenJson = (fs.writeTextFile as Mock).mock.calls[0][1];
      const parsed = JSON.parse(writtenJson);
      expect(parsed.version).toBe(1);
      expect(parsed.playlist.name).toBe('Test Playlist');
      expect(parsed.playlist.items).toHaveLength(2);

      await vi.waitFor(() => {
        expect(toastSuccess).toHaveBeenCalledWith('Playlist exported');
      });
    });

    it('does nothing when the user cancels the save dialog', async () => {
      (dialog.save as Mock).mockResolvedValueOnce(null);

      await PlaylistDetailWrapper.mount('test-playlist');
      await PlaylistDetailWrapper.exportJsonOption.click();

      expect(fs.writeTextFile).not.toHaveBeenCalled();
    });

    it('shows an error toast when writing the file fails', async () => {
      (dialog.save as Mock).mockResolvedValueOnce(
        '/downloads/Test Playlist.json',
      );
      (fs.writeTextFile as Mock).mockRejectedValueOnce(
        new Error('Permission denied'),
      );

      await PlaylistDetailWrapper.mount('test-playlist');
      await PlaylistDetailWrapper.exportJsonOption.click();

      await vi.waitFor(() => {
        expect(toastError).toHaveBeenCalledWith('Failed to export playlist', {
          description: 'Permission denied',
        });
      });
    });

    it('shows an error toast when the save dialog fails', async () => {
      (dialog.save as Mock).mockRejectedValueOnce(
        new Error('Dialog unavailable'),
      );

      await PlaylistDetailWrapper.mount('test-playlist');
      await PlaylistDetailWrapper.exportJsonOption.click();

      await vi.waitFor(() => {
        expect(toastError).toHaveBeenCalledWith('Failed to export playlist', {
          description: 'Dialog unavailable',
        });
      });
    });
  });

  describe('Add songs area inside playlist', () => {
    it('renders the Add songs panel for editable playlists and hides it for read-only playlists', async () => {
      await PlaylistDetailWrapper.mount('test-playlist');
      expect(
        screen.getByTestId('playlist-add-songs-panel'),
      ).toBeInTheDocument();

      PlaylistDetailWrapper.seedPlaylist(
        new PlaylistBuilder()
          .withId('readonly-playlist')
          .withName('Read-Only')
          .readOnly()
          .withOrigin({ provider: 'example-music', id: 'ext-1' })
          .withTrackNames(['Track A']),
      );
      await PlaylistDetailWrapper.mount('readonly-playlist');
      expect(
        screen.queryByTestId('playlist-add-songs-panel'),
      ).not.toBeInTheDocument();
    });

    it('searches via MetadataProvider and adds a track into the playlist', async () => {
      const searchMock = vi.fn(async () => ({
        tracks: [
          {
            title: 'Round Midnight',
            artists: [
              {
                name: 'Thelonious Monk',
                roles: ['primary'],
                source: { provider: 'test-meta', id: 'artist-monk' },
              },
            ],
            durationMs: 192000,
            source: { provider: 'test-meta', id: 'track-monk-1' },
          },
        ],
      }));
      providersHost.register(
        new MetadataProviderBuilder()
          .withId('test-meta')
          .withSearchCapabilities(['unified', 'tracks'])
          .withSearch(searchMock)
          .build(),
      );

      await PlaylistDetailWrapper.mount('test-playlist');

      const input = screen.getByTestId('playlist-add-songs-input');
      await userEvent.type(input, 'Round Midnight{Enter}');

      const resultRow = await screen.findByTestId('playlist-add-song-result');
      expect(resultRow).toHaveTextContent('Round Midnight');
      expect(resultRow).toHaveTextContent('Thelonious Monk');

      const addBtn = screen.getByTestId('playlist-add-song-button');
      expect(addBtn).toHaveTextContent('Add');
      await userEvent.click(addBtn);

      await waitFor(() => {
        const updated = usePlaylistStore
          .getState()
          .playlists.get('test-playlist');
        expect(updated?.items).toHaveLength(3);
        expect(updated?.items[2]?.track.title).toBe('Round Midnight');
      });

      expect(screen.getByTestId('playlist-add-song-button')).toHaveTextContent(
        'Added',
      );
      expect(screen.getByTestId('playlist-add-song-button')).toBeDisabled();
      expect(toastSuccess).toHaveBeenCalled();
    });

    it('lets the user pick a liked song to populate an empty playlist', async () => {
      PlaylistDetailWrapper.seedPlaylist(
        new PlaylistBuilder()
          .withId('empty-playlist')
          .withName('Empty Playlist'),
      );
      useFavoritesStore.setState({
        tracks: [
          {
            addedAtIso: new Date().toISOString(),
            ref: {
              title: 'Blue in Green',
              artists: [
                {
                  name: 'Miles Davis',
                  roles: ['primary'],
                  source: { provider: 'test', id: 'miles' },
                },
              ],
              durationMs: 327000,
              source: { provider: 'test', id: 'blue-in-green' },
            },
          },
        ],
      });

      await PlaylistDetailWrapper.mount('empty-playlist');
      expect(PlaylistDetailWrapper.emptyState).toBeInTheDocument();

      await userEvent.click(screen.getByTestId('playlist-add-songs-tab-liked'));

      const resultRow = await screen.findByTestId('playlist-add-song-result');
      expect(resultRow).toHaveTextContent('Blue in Green');

      await userEvent.click(screen.getByTestId('playlist-add-song-button'));

      await waitFor(() => {
        expect(PlaylistDetailWrapper.trackTable).toHaveTextContent(
          'Blue in Green',
        );
        expect(PlaylistDetailWrapper.emptyState).not.toBeInTheDocument();
      });
    });

    it('uses downloaded artwork in the add songs list', async () => {
      useDownloadStore.setState({
        items: {
          'download-1': {
            key: 'download-1',
            fileName: 'download-1.mp3',
            title: 'Downloaded Song',
            artist: 'Downloaded Artist',
            durationMs: 180000,
            artworkUrl: 'https://example.com/downloaded.jpg',
            downloadedAtIso: new Date().toISOString(),
          },
        },
        downloadingKeys: {},
      });

      await PlaylistDetailWrapper.mount('test-playlist');
      await userEvent.click(
        screen.getByTestId('playlist-add-songs-tab-downloaded'),
      );

      const row = await screen.findByTestId('playlist-add-song-result');
      expect(row.querySelector('img')).toHaveAttribute(
        'src',
        'https://example.com/downloaded.jpg',
      );
    });

    it('falls back to streaming provider search when no metadata provider is registered', async () => {
      const streamingSearch = vi.fn(async () => [
        {
          id: 'yt-fallback-1',
          title: 'Daft Punk - Digital Love',
          durationMs: 298000,
          failed: false,
          source: { provider: 'youtube', id: 'yt-fallback-1' },
        },
      ]);
      providersHost.register(
        new StreamingProviderBuilder()
          .withSearchForTrack(streamingSearch)
          .build(),
      );

      await PlaylistDetailWrapper.mount('test-playlist');

      const input = screen.getByTestId('playlist-add-songs-input');
      await userEvent.type(input, 'Digital Love{Enter}');

      const resultRow = await screen.findByTestId('playlist-add-song-result');
      expect(resultRow).toHaveTextContent('Digital Love');
      expect(resultRow).toHaveTextContent('Daft Punk');
      expect(streamingSearch).toHaveBeenCalledWith('', 'Digital Love');
    });
  });
});
