import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import {
  fetchLibraryPage,
  LIBRARY_CHANGED_EVENT,
  normalizeLibraryPageRequest,
  type LibraryPageQuery,
} from '../services/localLibrary';
import type {
  LibraryPage,
  LibraryPageRequest,
} from '../services/tauri/bindings';
import { errorMessage } from '../utils/errorMessage';

export const useLibraryPage = (query: LibraryPageQuery = {}) => {
  const requestKey = JSON.stringify(normalizeLibraryPageRequest(query));
  const request = useMemo(
    () => JSON.parse(requestKey) as LibraryPageRequest,
    [requestKey],
  );
  const [page, setPage] = useState<LibraryPage | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const requestIdRef = useRef(0);

  useEffect(() => {
    let active = true;
    const requestId = ++requestIdRef.current;
    setLoading(true);
    setError(null);

    fetchLibraryPage(request)
      .then((result) => {
        if (!active || requestId !== requestIdRef.current) {
          return;
        }
        setPage(result);
      })
      .catch((cause: unknown) => {
        if (!active || requestId !== requestIdRef.current) {
          return;
        }
        setError(errorMessage(cause));
      })
      .finally(() => {
        if (active && requestId === requestIdRef.current) {
          setLoading(false);
        }
      });

    return () => {
      active = false;
    };
  }, [request, reloadToken]);

  useEffect(() => {
    const cleanup = new AbortController();
    const unlistening = listen(LIBRARY_CHANGED_EVENT, () => {
      if (!cleanup.signal.aborted) {
        setReloadToken((token) => token + 1);
      }
    });

    return () => {
      cleanup.abort();
      void unlistening.then((unlisten) => unlisten());
    };
  }, []);

  const refresh = useCallback(() => {
    setReloadToken((token) => token + 1);
  }, []);

  return { page, loading, error, refresh };
};
