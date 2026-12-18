import { beforeEach, describe, expect, it, vi } from 'vitest';

import { clearDisposableCaches, getStorageBreakdown } from './storage';

const storageMocks = vi.hoisted(() => ({
  storageBreakdown: vi.fn(),
  storageClearCache: vi.fn(),
  trim: vi.fn(),
}));

vi.mock('./tauri/bindings', () => ({
  commands: {
    storageBreakdown: storageMocks.storageBreakdown,
    storageClearCache: storageMocks.storageClearCache,
  },
}));
vi.mock('./cacheControl', () => ({
  trimInMemoryCaches: storageMocks.trim,
}));

describe('storage service', () => {
  beforeEach(() => {
    storageMocks.storageBreakdown.mockReset();
    storageMocks.storageClearCache.mockReset();
    storageMocks.trim.mockReset();
  });

  it('reports desktop breakdown with local files unknown', async () => {
    storageMocks.storageBreakdown.mockResolvedValue({
      cacheBytes: 10,
      downloadsBytes: 200,
      historyBytes: 30,
      pluginsBytes: 40,
    });

    await expect(getStorageBreakdown()).resolves.toEqual({
      cacheBytes: 10,
      downloadBytes: 200,
      localFilesBytes: null,
      historyBytes: 30,
      pluginsBytes: 40,
    });
  });

  it('clamps invalid negative sizes to zero', async () => {
    storageMocks.storageBreakdown.mockResolvedValue({
      cacheBytes: -5,
      downloadsBytes: Number.NaN,
      historyBytes: 0,
      pluginsBytes: 7,
    });

    await expect(getStorageBreakdown()).resolves.toEqual({
      cacheBytes: 0,
      downloadBytes: 0,
      localFilesBytes: null,
      historyBytes: 0,
      pluginsBytes: 7,
    });
  });

  it('clears in-memory and native disposable caches together', async () => {
    storageMocks.storageClearCache.mockResolvedValue({
      removedBytes: 12,
      removedFiles: 2,
    });

    await clearDisposableCaches();

    expect(storageMocks.trim).toHaveBeenCalledWith('clear-cache');
    expect(storageMocks.storageClearCache).toHaveBeenCalledTimes(1);
  });
});
