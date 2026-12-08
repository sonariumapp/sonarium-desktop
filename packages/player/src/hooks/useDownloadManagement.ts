import { useMemo } from 'react';

import { useDownloadStore } from '../stores/downloadStore';

export const useDownloadManagement = () => {
  const items = useDownloadStore((state) => state.items);
  const downloadingKeys = useDownloadStore((state) => state.downloadingKeys);
  const isBatchDownloading = useDownloadStore(
    (state) => state.isBatchDownloading,
  );
  const batchProgress = useDownloadStore((state) => state.batchProgress);
  const clearAllDownloads = useDownloadStore(
    (state) => state.clearAllDownloads,
  );
  const loadFromDisk = useDownloadStore((state) => state.loadFromDisk);

  const stats = useMemo(() => {
    const entries = Object.values(items);
    const sorted = [...entries].sort((a, b) =>
      (b.downloadedAtIso ?? '').localeCompare(a.downloadedAtIso ?? ''),
    );
    return {
      total: entries.length,
      downloading: Object.values(downloadingKeys).filter(Boolean).length,
      recent: sorted.slice(0, 20),
    };
  }, [items, downloadingKeys]);

  return {
    items,
    stats,
    isBatchDownloading,
    batchProgress,
    clearAllDownloads,
    refreshDownloads: loadFromDisk,
  };
};
