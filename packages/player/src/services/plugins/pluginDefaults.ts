import { pluginMarketplaceApi } from '../../apis/pluginMarketplaceApi';
import { isAndroidRuntime } from '../../utils/runtime';
import { Logger } from '../logger';
import { providersHost } from '../providersHost';
import { installMarketplacePlugin } from './pluginInstall';
import { listRegistryEntries } from './pluginRegistry';

const SEEDED_KEY = 'nuclear.plugins.defaultsSeeded.v1';

// A metadata provider is required before search works, and a streaming
// provider is required before anything can play. Ship both as defaults so a
// fresh install is usable without a trip through the plugin store.
const DEFAULT_PLUGIN_IDS = [
  'nuclear-plugin-monochrome',
  'nuclear-plugin-youtube',
  'nuclear-plugin-soundcloud',
  'nuclear-plugin-something',
  'nuclear-plugin-apple-artwork',
  'nuclear-plugin-deezer-dashboard',
] as const;

const hasSeeded = (): boolean => {
  try {
    return localStorage.getItem(SEEDED_KEY) === '1';
  } catch {
    return false;
  }
};

const markSeeded = (): void => {
  try {
    localStorage.setItem(SEEDED_KEY, '1');
  } catch {
    // Storage can be unavailable; seeding is still a no-op next launch
    // because the registry will have entries.
  }
};

const alreadyHasUserPlugins = (
  entries: Awaited<ReturnType<typeof listRegistryEntries>>,
): boolean =>
  entries.some(
    (entry) =>
      !DEFAULT_PLUGIN_IDS.includes(
        entry.id as (typeof DEFAULT_PLUGIN_IDS)[number],
      ),
  );

export const ensureDefaultPlugins = async (): Promise<void> => {
  if (!isAndroidRuntime() || hasSeeded()) {
    return;
  }

  try {
    const entries = await listRegistryEntries();
    if (alreadyHasUserPlugins(entries)) {
      markSeeded();
      return;
    }

    const installed = new Set(entries.map((entry) => entry.id));
    const marketplace = await pluginMarketplaceApi.getPlugins();

    for (const id of DEFAULT_PLUGIN_IDS) {
      if (installed.has(id)) {
        continue;
      }
      const plugin = marketplace.find((candidate) => candidate.id === id);
      if (!plugin) {
        continue;
      }
      try {
        await installMarketplacePlugin(plugin);
        installed.add(id);
      } catch (error) {
        Logger.plugins.warn(
          `Failed to install default plugin ${id}: ${
            error instanceof Error ? error.message : String(error)
          }`,
        );
      }
    }

    if (DEFAULT_PLUGIN_IDS.every((id) => installed.has(id))) {
      markSeeded();
    }
    // Defaults are installed after the first bootstrap pass; resolve again so
    // metadata=Spotify, streaming=Monochrome and dashboard=Deezer win.
    providersHost.resolveActiveOnBootstrap();
  } catch (error) {
    Logger.plugins.warn(
      `Default plugin seeding skipped: ${
        error instanceof Error ? error.message : String(error)
      }`,
    );
  }
};
