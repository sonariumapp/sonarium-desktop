import { usePluginStore } from '../../stores/pluginStore';
import { useStartupStore } from '../../stores/startupStore';
import { errorMessage } from '../../utils/errorMessage';
import { providersHost } from '../providersHost';
import { createPluginAPI } from './createPluginAPI';
import { checkAndUpdatePlugins } from './pluginAutoUpdate';
import { ensureDefaultPlugins } from './pluginDefaults';
import { isManagedPluginPath } from './pluginDir';
import { withRegistryIcon } from './pluginIcon';
import { PluginLoader } from './PluginLoader';
import {
  getRegistryEntry,
  listRegistryEntries,
  setRegistryEntryWarnings,
} from './pluginRegistry';

const PLUGIN_LOAD_TIMEOUT_MS = 15_000;

export const withTimeout = async <T>(
  task: Promise<T>,
  label: string,
  timeoutMs = PLUGIN_LOAD_TIMEOUT_MS,
): Promise<T> => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(
      () => reject(new Error(`${label} timed out`)),
      timeoutMs,
    );
  });
  try {
    return await Promise.race([task, timeout]);
  } finally {
    if (timer) {
      clearTimeout(timer);
    }
  }
};

export const hydratePluginsFromRegistry = async (): Promise<void> => {
  useStartupStore.getState().startStartup();
  const now = Date.now();
  const entries = (await listRegistryEntries()).sort(
    (a, b) =>
      new Date(a.installedAt).getTime() - new Date(b.installedAt).getTime(),
  );

  for (const entry of entries) {
    // TODO: Support non-managed paths (dev plugins)
    if (!(await isManagedPluginPath(entry.path))) {
      continue;
    }
    const pluginLoadStartTime = Date.now();
    try {
      const loader = new PluginLoader(entry.path);
      const metadata = withRegistryIcon(
        await loader.loadMetadata(),
        entry.icon,
      );
      const api = createPluginAPI(metadata.id, metadata.displayName);
      // A plugin with a broken entry can hang its TypeScript compile forever.
      // Time it out so one bad plugin cannot block startup or the rest of the
      // registry.
      const { instance } = await withTimeout(
        loader.load(api),
        `Plugin ${entry.id}`,
      );
      const warnings = entry.warnings ?? loader.getWarnings() ?? [];
      usePluginStore.setState((state) => ({
        plugins: {
          ...state.plugins,
          [entry.id]: {
            metadata,
            path: entry.path,
            enabled: false,
            warning: warnings.length > 0,
            warnings,
            installationMethod: entry.installationMethod,
            originalPath: entry.originalPath,
            instance,
            api,
          },
        },
      }));
      if (entry.enabled) {
        await usePluginStore.getState().enablePlugin(entry.id);
      }
      // The plugin loaded cleanly this pass, so warnings persisted by an
      // earlier failed attempt are stale; clear them.
      await setRegistryEntryWarnings(entry.id, []);
    } catch (error) {
      const message = errorMessage(error);
      const current = await getRegistryEntry(entry.id);
      const merged = Array.from(
        new Set([...(current?.warnings ?? []), message]),
      );
      await setRegistryEntryWarnings(entry.id, merged);
    } finally {
      const pluginLoadFinishTime = Date.now();
      useStartupStore
        .getState()
        .setPluginDuration(
          entry.id,
          pluginLoadFinishTime - pluginLoadStartTime,
        );
    }
  }

  providersHost.resolveActiveOnBootstrap();

  const startupFinishTime = Date.now();
  useStartupStore.getState().finishStartup(startupFinishTime - now);

  void ensureDefaultPlugins();
  schedulePluginUpdateCheck();
};

// Auto-update is not needed to show the app. Let startup and the first
// interaction settle, then check the registry on an idle frame. The timeout
// keeps the check from being postponed forever on a busy phone.
const schedulePluginUpdateCheck = (): void => {
  const run = () => {
    void checkAndUpdatePlugins();
  };
  if (typeof requestIdleCallback === 'function') {
    requestIdleCallback(run, { timeout: 15_000 });
    return;
  }
  setTimeout(run, 5_000);
};
