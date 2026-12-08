import { type MarketplacePlugin } from '../../apis/pluginMarketplaceApi';
import { usePluginStore } from '../../stores/pluginStore';
import { providersHost } from '../providersHost';
import { cleanupDownload, downloadAndExtractPlugin } from './pluginDownloader';
import { upsertRegistryEntry } from './pluginRegistry';

export const installMarketplacePlugin = async (
  plugin: MarketplacePlugin,
): Promise<void> => {
  const { version, downloadUrl, sha256 } = plugin;
  if (!version || !downloadUrl || !sha256) {
    throw new Error(
      'plugin release is missing version, download url or sha256',
    );
  }

  const extractedPath = await downloadAndExtractPlugin({
    pluginId: plugin.id,
    downloadUrl,
    sha256,
  });

  try {
    // Reinstalling over a loaded plugin: unload it first, so
    // loadPluginFromPath does not early-return and leave the registry
    // pointing at the temp download path that cleanup removes below.
    if (usePluginStore.getState().plugins[plugin.id]) {
      await usePluginStore.getState().unloadPlugin(plugin.id);
    }

    const now = new Date().toISOString();
    await upsertRegistryEntry({
      id: plugin.id,
      version,
      path: extractedPath,
      installationMethod: 'store',
      icon: plugin.icon,
      enabled: false,
      installedAt: now,
      lastUpdatedAt: now,
    });

    await usePluginStore.getState().loadPluginFromPath(extractedPath);
    await usePluginStore.getState().enablePlugin(plugin.id);
    providersHost.resolveActiveOnBootstrap();
  } finally {
    await cleanupDownload(plugin.id);
  }
};
