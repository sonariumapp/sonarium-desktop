import { trimInMemoryCaches } from './cacheControl';
import { commands } from './tauri/bindings';

export type StorageBreakdown = {
  cacheBytes: number;
  downloadBytes: number;
  localFilesBytes: number | null;
  historyBytes: number;
  pluginsBytes: number;
};

const nonNegative = (value: unknown): number => {
  const numeric = Number(value);
  return Number.isFinite(numeric) && numeric > 0 ? numeric : 0;
};

export const getStorageBreakdown = async (): Promise<StorageBreakdown> => {
  const appData = await commands.storageBreakdown();
  return {
    cacheBytes: nonNegative(appData.cacheBytes),
    downloadBytes: nonNegative(appData.downloadsBytes),
    // Desktop keeps imported local files in the same app-managed downloads
    // folder, so a separate size is not reported rather than double counted.
    localFilesBytes: null,
    historyBytes: nonNegative(appData.historyBytes),
    pluginsBytes: nonNegative(appData.pluginsBytes),
  };
};

export const clearDisposableCaches = async (): Promise<void> => {
  trimInMemoryCaches('clear-cache');
  await commands.storageClearCache();
};
