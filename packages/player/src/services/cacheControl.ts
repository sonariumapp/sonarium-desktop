import { streamVerificationApi } from '../apis/streamVerificationApi';
import { clearMobileLyricsCache } from './mobileLyrics';
import { clearPluginCompileCache } from './plugins/pluginCompiler';
import { clearStreamingHostCaches } from './streamingHost';

export type CacheTrimReason = 'clear-cache' | 'startup' | 'memory-pressure';

/**
 * Drop in-memory caches that can be rebuilt from disk or the network.
 * User data (downloads, local files, playlists, history, settings, plugins)
 * is never touched.
 */
export const trimInMemoryCaches = (
  reason: CacheTrimReason = 'memory-pressure',
) => {
  clearMobileLyricsCache();
  clearStreamingHostCaches();
  streamVerificationApi.clearCache();
  clearPluginCompileCache();
  if (typeof console !== 'undefined' && import.meta.env.DEV) {
    console.debug(`[cache] dropped in-memory caches (${reason})`);
  }
};
