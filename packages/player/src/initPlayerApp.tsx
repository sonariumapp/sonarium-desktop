import React from 'react';

import App from './App';
import { initLogStream } from './hooks/useLogStream';
import { applyThemeFromSettingsIfAny } from './services/advancedThemeService';
import { startAdvancedThemeWatcher } from './services/advancedThemeWatcher';
import { initBridgeHandler } from './services/bridge/bridgeHandler';
import { registerBuiltInCoreSettings } from './services/coreSettings';
import { initDiscordHandler } from './services/discordHandler';
import { initDiscoveryService } from './services/discoveryService';
import { installDynamicStyleAdoption } from './services/dynamicStyles';
import { initHistoryService } from './services/history';
import { initHttpApiHandler } from './services/httpApi';
import {
  applyLanguageFromSettings,
  initLanguageWatcher,
} from './services/languageService';
import { loadMarketplaceThemes } from './services/marketplaceThemeDirService';
import { initMcpHandler } from './services/mcp';
import { initMobileEnhancements } from './services/mobileEnhancements';
import { initMpdHandler } from './services/mpd';
import { initPlaybackEventBridge } from './services/playbackEventBridge';
import { hydratePluginsFromRegistry } from './services/plugins/pluginBootstrap';
import { providersHost } from './services/providersHost';
import { reportAnonymousUsage } from './services/telemetryService';
import { getEffectiveDark } from './services/themePreference';
import { ytdlpHost } from './services/ytdlpHost';
import { initializeCustomWallpaperStore } from './stores/customWallpaperStore';
import { initializeDownloadStore } from './stores/downloadStore';
import { initializeFavoritesStore } from './stores/favoritesStore';
import { initializePlaylistStore } from './stores/playlistStore';
import { initializeQueueStore } from './stores/queue/queueStore';
import { initializeSettingsStore } from './stores/settingsStore';
import { initializeShortcutsStore } from './stores/shortcutsStore';
import { initializeStreamVerificationStore } from './stores/streamVerificationStore';
import { hydrateThemeStore } from './stores/themeStore';
import { useUpdaterStore } from './stores/updaterStore';
import { isAndroidRuntime } from './utils/runtime';

const registerBuiltInYoutubeProvider = () => {
  if (providersHost.get('youtube', 'streaming')) {
    return;
  }
  providersHost.register({
    id: 'youtube',
    kind: 'streaming',
    name: 'YouTube',
    searchForTrack: async (artist: string, title: string) => {
      const safeTitle = title.replace(/"/g, '');
      const [quoted, plain] = await Promise.allSettled([
        ytdlpHost.search(`${artist} "${safeTitle}"`),
        ytdlpHost.search(`${artist} ${title}`),
      ]);
      const raw = [
        ...(quoted.status === 'fulfilled' ? quoted.value : []),
        ...(plain.status === 'fulfilled' ? plain.value : []),
      ];
      const seen = new Set<string>();
      return raw
        .filter((r) => {
          if (seen.has(r.id)) {
            return false;
          }
          seen.add(r.id);
          return true;
        })
        .map((r) => ({
          id: r.id,
          title: r.title,
          durationMs: r.duration ? r.duration * 1000 : undefined,
          thumbnail: r.thumbnail ?? undefined,
          failed: false,
          source: { provider: 'youtube', id: r.id },
        }));
    },
    getStreamUrl: async (candidateId: string) => {
      const info = await ytdlpHost.getStream(
        `https://www.youtube.com/watch?v=${candidateId}`,
      );
      return {
        url: info.stream_url,
        protocol: 'https',
        durationMs: info.duration ? info.duration * 1000 : undefined,
        container: info.container ?? undefined,
        codec: info.codec ?? undefined,
        source: { provider: 'youtube', id: candidateId },
      };
    },
  });
};

const initializeStores = async (): Promise<void> => {
  // Settings are read by the other stores, so load them first. The rest are
  // independent files: running them together avoids a chain of IPC round
  // trips before the first paint, which is noticeable on low-end phones.
  await initializeSettingsStore();
  await Promise.all([
    initializeShortcutsStore(),
    initializeDownloadStore(),
    initializeCustomWallpaperStore().catch(() => {}),
    initializeQueueStore(),
    initializeFavoritesStore(),
    initializeStreamVerificationStore(),
    initializePlaylistStore(),
  ]);
  await registerBuiltInYoutubeProvider();
};

const initRemoteControl = () => {
  if (isAndroidRuntime()) {
    // Nuclear Jam is opt-in and only starts its local server when the user
    // turns it on. MCP, MPD and Discord stay desktop-only. The bridge must be ready
    // before the server starts because it loads paired device tokens through
    // the bridge during startup.
    return initBridgeHandler()
      .catch(() => {})
      .then(() => initHttpApiHandler().catch(() => {}));
  }
  return initMcpHandler()
    .catch(() => {})
    .then(() => initMpdHandler().catch(() => {}))
    .then(() => initBridgeHandler().catch(() => {}))
    .then(() => initHttpApiHandler().catch(() => {}));
};

const initLanguage = () =>
  applyLanguageFromSettings().then(() => initLanguageWatcher());

const initThemes = (marketplaceThemes: Promise<void>) =>
  startAdvancedThemeWatcher()
    .catch(() => {})
    .then(() => marketplaceThemes)
    .then(() => {
      try {
        hydrateThemeStore();
      } catch {
        // Ignore
      }
    })
    .then(() => applyThemeFromSettingsIfAny().catch(() => {}));

const startBackgroundTasks = () => {
  initMobileEnhancements();
  void hydratePluginsFromRegistry();
  void useUpdaterStore
    .getState()
    .checkForUpdate()
    .catch(() => {});
  void reportAnonymousUsage().catch(() => {});
};

export const initPlayerApp = async (
  root: ReturnType<typeof import('react-dom/client').createRoot>,
) => {
  initLogStream();

  // The theme scan only needs app storage, so overlap it with store hydration
  // instead of adding another serial step before the first paint.
  const marketplaceThemes = loadMarketplaceThemes().catch(() => {});

  await initializeStores().then(() => registerBuiltInCoreSettings());

  // Nothing below depends on the order of the others, so do not make the
  // phone wait for each IPC round trip in turn.
  await Promise.all([
    initDiscoveryService(),
    initRemoteControl(),
    initPlaybackEventBridge(),
    initHistoryService(),
    initLanguage(),
    initThemes(marketplaceThemes),
    ...(isAndroidRuntime() ? [] : [initDiscordHandler()]),
  ]);

  // Apply the persisted mode before the first React paint so explicit light
  // or dark users do not see the opposite theme flash in.
  document.documentElement.setAttribute(
    'data-theme',
    getEffectiveDark() ? 'dark' : 'light',
  );

  // Themes, Sonner and plugins inject <style> tags. Some Android WebViews do
  // not attach a stylesheet to those, so adopt them as constructed sheets.
  installDynamicStyleAdoption();

  root.render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );

  // Plugin hydration, updater check, and mobile bridge listening are needed for
  // the first interaction, not for the first frame. Start them once React has
  // been handed the tree so they no longer sit on the path to first paint.
  startBackgroundTasks();
};
