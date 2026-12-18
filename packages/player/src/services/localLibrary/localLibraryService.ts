import type {
  ArtworkPayload,
  ImportJob,
  LibraryPage,
  LibraryPageRequest,
  LibraryRoot,
  LibraryStats,
  LibraryTrack,
} from '../tauri/bindings';
import { commands } from '../tauri/bindings';
import { rethrowAsError } from '../tauri/results';

export const LIBRARY_CHANGED_EVENT = 'library://changed';
export const DEFAULT_LIBRARY_PAGE_SIZE = 50;
export const MAX_LIBRARY_PAGE_SIZE = 200;

export type LibraryPageQuery = Partial<
  Omit<LibraryPageRequest, 'limit' | 'offset'>
> & {
  limit?: number;
  offset?: number;
};

export const normalizeLibraryPageRequest = (
  query: LibraryPageQuery = {},
): LibraryPageRequest => {
  const rawLimit = Math.trunc(query.limit ?? DEFAULT_LIBRARY_PAGE_SIZE);
  const rawOffset = Math.trunc(query.offset ?? 0);
  const limit = Number.isFinite(rawLimit)
    ? Math.min(MAX_LIBRARY_PAGE_SIZE, Math.max(1, rawLimit))
    : DEFAULT_LIBRARY_PAGE_SIZE;
  const offset = Number.isFinite(rawOffset) ? Math.max(0, rawOffset) : 0;
  const search = query.search?.trim() || null;
  return {
    limit,
    offset,
    search,
    sort: query.sort ?? null,
    direction: query.direction ?? null,
    rootId: query.rootId ?? null,
    available: query.available ?? null,
    artist: query.artist?.trim() || null,
    album: query.album?.trim() || null,
  };
};

export const artworkDataUri = (payload: ArtworkPayload): string =>
  `data:${payload.mimeType};base64,${payload.data}`;

export const fetchLibraryPage = (
  query: LibraryPageQuery = {},
): Promise<LibraryPage> =>
  commands
    .libraryPage(normalizeLibraryPageRequest(query))
    .catch(rethrowAsError);

export const startLibraryImport = (path: string): Promise<ImportJob> =>
  commands.libraryImportStart(path).catch(rethrowAsError);

export const resumeLibraryImport = (jobId: string): Promise<ImportJob> =>
  commands.libraryImportResume(jobId).catch(rethrowAsError);

export const cancelLibraryImport = (jobId: string): Promise<boolean> =>
  commands.libraryImportCancel(jobId).catch(rethrowAsError);

export const fetchLibraryImportStatus = (jobId: string): Promise<ImportJob> =>
  commands.libraryImportStatus(jobId).catch(rethrowAsError);

export const listLibraryImportJobs = (): Promise<ImportJob[]> =>
  commands.libraryImportJobs().catch(rethrowAsError);

export const listLibraryRoots = (): Promise<LibraryRoot[]> =>
  commands.libraryRoots().catch(rethrowAsError);

export const removeLibraryRoot = (rootId: number): Promise<boolean> =>
  commands.libraryRemoveRoot(rootId).catch(rethrowAsError);

export const fetchLibraryStats = (): Promise<LibraryStats> =>
  commands.libraryStats().catch(rethrowAsError);

export const relinkLibraryTrack = (
  trackId: number,
  path: string,
): Promise<LibraryTrack> =>
  commands.libraryRelink(trackId, path).catch(rethrowAsError);

export const fetchLibraryArtwork = (
  hash: string,
): Promise<ArtworkPayload | null> =>
  commands.libraryArtworkGet(hash).catch(rethrowAsError);

export const fetchLibraryVersion = (): Promise<number> =>
  commands.libraryVersion().catch(rethrowAsError);

export const takeLibraryRecoveryNotice = (): Promise<string | null> =>
  commands.libraryTakeRecoveryNotice().catch(rethrowAsError);
