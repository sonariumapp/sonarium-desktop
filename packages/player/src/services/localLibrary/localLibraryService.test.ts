import {
  artworkDataUri,
  cancelLibraryImport,
  DEFAULT_LIBRARY_PAGE_SIZE,
  fetchLibraryArtwork,
  fetchLibraryPage,
  MAX_LIBRARY_PAGE_SIZE,
  normalizeLibraryPageRequest,
  relinkLibraryTrack,
  resumeLibraryImport,
  startLibraryImport,
  takeLibraryRecoveryNotice,
} from './localLibraryService';

const commandMocks = await vi.hoisted(async () => {
  const { TauriCommandMocks } = await import('../../test/utils/commandMocks');
  return new TauriCommandMocks();
});

vi.mock('../tauri/bindings', () => commandMocks.moduleFactory());

describe('local library service', () => {
  beforeEach(() => {
    commandMocks.reset();
  });

  it('normalizes paging requests with a capped page size', () => {
    expect(normalizeLibraryPageRequest()).toEqual({
      limit: DEFAULT_LIBRARY_PAGE_SIZE,
      offset: 0,
      search: null,
      sort: null,
      direction: null,
      rootId: null,
      available: null,
      artist: null,
      album: null,
    });

    expect(
      normalizeLibraryPageRequest({
        limit: 9999,
        offset: -5,
        search: '  beta ',
        artist: ' Artist ',
      }),
    ).toMatchObject({
      limit: MAX_LIBRARY_PAGE_SIZE,
      offset: 0,
      search: 'beta',
      artist: 'Artist',
    });

    expect(
      normalizeLibraryPageRequest({ limit: 0, offset: 2.9 }),
    ).toMatchObject({ limit: 1, offset: 2 });
  });

  it('forwards paged queries and surfaces command errors', async () => {
    const page = { items: [], total: 0, version: 1 };
    commandMocks.command('libraryPage').mockResolvedValueOnce(page);

    await expect(fetchLibraryPage({ search: 'beta', limit: 25 })).resolves.toBe(
      page,
    );
    expect(commandMocks.command('libraryPage')).toHaveBeenCalledWith({
      limit: 25,
      offset: 0,
      search: 'beta',
      sort: null,
      direction: null,
      rootId: null,
      available: null,
      artist: null,
      album: null,
    });

    commandMocks
      .command('libraryPage')
      .mockRejectedValueOnce(new Error('catalog offline'));
    await expect(fetchLibraryPage()).rejects.toThrow('catalog offline');
  });

  it('wraps import, relink, artwork and recovery commands', async () => {
    const job = {
      id: 'job-1',
      rootId: 1,
      rootPath: '/music',
      status: 'pending',
      createdAt: 1,
      updatedAt: 1,
      total: 0,
      processed: 0,
      imported: 0,
      updated: 0,
      unchanged: 0,
      skipped: 0,
      failed: 0,
      currentPath: null,
      error: null,
    };
    commandMocks.command('libraryImportStart').mockResolvedValueOnce(job);
    commandMocks.command('libraryImportResume').mockResolvedValueOnce({
      ...job,
      status: 'pending',
    });
    commandMocks.command('libraryImportCancel').mockResolvedValueOnce(true);
    commandMocks.command('libraryRelink').mockResolvedValueOnce({
      id: 7,
      rootId: 1,
      path: '/music/moved.wav',
      fileName: 'moved.wav',
      title: 'Moved',
      artist: null,
      album: null,
      durationMs: 1,
      trackNo: null,
      format: 'wav',
      fileSize: 10,
      modifiedMs: 2,
      artworkHash: null,
      available: true,
      unavailableSince: null,
      indexedAt: 1,
      updatedAt: 3,
    });
    commandMocks.command('libraryArtworkGet').mockResolvedValueOnce({
      hash: 'abc',
      mimeType: 'image/png',
      data: 'aGVsbG8=',
    });
    commandMocks
      .command('libraryTakeRecoveryNotice')
      .mockResolvedValueOnce('/data/library.db.corrupt-1');

    await startLibraryImport('/music');
    await resumeLibraryImport('job-1');
    await cancelLibraryImport('job-1');
    await relinkLibraryTrack(7, '/music/moved.wav');
    const artwork = await fetchLibraryArtwork('abc');
    const notice = await takeLibraryRecoveryNotice();

    expect(commandMocks.command('libraryImportStart')).toHaveBeenCalledWith(
      '/music',
    );
    expect(commandMocks.command('libraryImportResume')).toHaveBeenCalledWith(
      'job-1',
    );
    expect(commandMocks.command('libraryImportCancel')).toHaveBeenCalledWith(
      'job-1',
    );
    expect(commandMocks.command('libraryRelink')).toHaveBeenCalledWith(
      7,
      '/music/moved.wav',
    );
    expect(artwork?.hash).toBe('abc');
    expect(notice).toBe('/data/library.db.corrupt-1');
    expect(artworkDataUri(artwork!)).toBe('data:image/png;base64,aGVsbG8=');
  });
});
