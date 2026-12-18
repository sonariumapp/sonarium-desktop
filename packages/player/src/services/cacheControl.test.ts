import { afterEach, describe, expect, it, vi } from 'vitest';

import { trimInMemoryCaches } from './cacheControl';

const clears = vi.hoisted(() => ({
  lyrics: vi.fn(),
  streaming: vi.fn(),
  streamVerification: vi.fn(),
  pluginCompiler: vi.fn(),
}));

vi.mock('./mobileLyrics', () => ({ clearMobileLyricsCache: clears.lyrics }));
vi.mock('./streamingHost', () => ({
  clearStreamingHostCaches: clears.streaming,
}));
vi.mock('../apis/streamVerificationApi', () => ({
  streamVerificationApi: { clearCache: clears.streamVerification },
}));
vi.mock('./plugins/pluginCompiler', () => ({
  clearPluginCompileCache: clears.pluginCompiler,
}));

describe('cacheControl', () => {
  afterEach(() => {
    vi.clearAllMocks();
  });

  it('drops lyrics, candidate, stream verification and plugin caches together', () => {
    trimInMemoryCaches('clear-cache');

    expect(clears.lyrics).toHaveBeenCalledTimes(1);
    expect(clears.streaming).toHaveBeenCalledTimes(1);
    expect(clears.streamVerification).toHaveBeenCalledTimes(1);
    expect(clears.pluginCompiler).toHaveBeenCalledTimes(1);
  });
});
