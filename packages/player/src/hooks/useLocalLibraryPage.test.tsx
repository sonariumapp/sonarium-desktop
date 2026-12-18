import { act, renderHook, waitFor } from '@testing-library/react';

import { LIBRARY_CHANGED_EVENT } from '../services/localLibrary';
import type { LibraryPage } from '../services/tauri/bindings';
import { emit } from '../test/utils/eventMocks';
import { useLibraryPage } from './useLocalLibraryPage';

const commandMocks = await vi.hoisted(async () => {
  const { TauriCommandMocks } = await import('../test/utils/commandMocks');
  return new TauriCommandMocks();
});

vi.mock('../services/tauri/bindings', () => commandMocks.moduleFactory());

const pageWithTitle = (title: string, version: number): LibraryPage => ({
  items: [
    {
      id: 1,
      rootId: 1,
      path: '/music/song.wav',
      fileName: 'song.wav',
      title,
      artist: null,
      album: null,
      durationMs: null,
      trackNo: null,
      format: 'wav',
      fileSize: 1,
      modifiedMs: 1,
      artworkHash: null,
      available: true,
      unavailableSince: null,
      indexedAt: 1,
      updatedAt: 1,
    },
  ],
  total: 1,
  version,
});

describe('useLibraryPage', () => {
  beforeEach(() => {
    commandMocks.reset();
  });

  it('loads a page and refreshes when the library change event fires', async () => {
    commandMocks
      .command('libraryPage')
      .mockResolvedValueOnce(pageWithTitle('First', 1))
      .mockResolvedValueOnce(pageWithTitle('Updated', 2));

    const { result } = renderHook(() => useLibraryPage({ limit: 10 }));

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.page?.items[0].title).toBe('First');
    expect(commandMocks.command('libraryPage')).toHaveBeenCalledWith(
      expect.objectContaining({ limit: 10, offset: 0 }),
    );

    await act(async () => {
      await emit(LIBRARY_CHANGED_EVENT, { version: 2 });
    });
    await waitFor(() =>
      expect(result.current.page?.items[0].title).toBe('Updated'),
    );
    expect(commandMocks.command('libraryPage')).toHaveBeenCalledTimes(2);
  });

  it('ignores stale responses after the query changes', async () => {
    let resolveFirst!: (page: LibraryPage) => void;
    const first = new Promise<LibraryPage>((resolve) => {
      resolveFirst = resolve;
    });
    commandMocks
      .command('libraryPage')
      .mockReturnValueOnce(first)
      .mockResolvedValueOnce(pageWithTitle('Second', 2));

    const { result, rerender } = renderHook(
      ({ limit }: { limit: number }) => useLibraryPage({ limit }),
      { initialProps: { limit: 10 } },
    );

    await waitFor(() =>
      expect(commandMocks.command('libraryPage')).toHaveBeenCalledTimes(1),
    );
    rerender({ limit: 20 });
    await waitFor(() =>
      expect(result.current.page?.items[0].title).toBe('Second'),
    );

    await act(async () => {
      resolveFirst(pageWithTitle('Stale', 1));
      await first;
    });
    expect(result.current.page?.items[0].title).toBe('Second');
  });

  it('exposes load errors and recovers on refresh', async () => {
    commandMocks
      .command('libraryPage')
      .mockRejectedValueOnce(new Error('database busy'))
      .mockResolvedValueOnce(pageWithTitle('Recovered', 2));

    const { result } = renderHook(() => useLibraryPage());

    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.error).toBe('database busy');
    expect(result.current.page).toBeNull();

    act(() => result.current.refresh());
    await waitFor(() =>
      expect(result.current.page?.items[0].title).toBe('Recovered'),
    );
    expect(result.current.error).toBeNull();
  });
});
