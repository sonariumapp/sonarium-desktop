import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';
import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { toast } from 'sonner';
import { create } from 'zustand';

import {
  BACKEND_API_URL_SETTING,
  getLatestDesktopRelease,
  isBackendApiEnabled,
  type DesktopRelease,
} from '../services/backendApi';
import { Logger } from '../services/logger';
import { errorMessage } from '../utils/errorMessage';
import { reportError } from '../utils/logging';
import { getSetting } from './settingsStore';

export const CURRENT_RELEASE_VERSION = '1.0.0-beta.1';
const GITHUB_LATEST_RELEASE_URL =
  'https://api.github.com/repos/sonariumapp/sonarium-desktop/releases/latest';

const externalFallbackUpdates = new WeakSet<object>();
const externalFallbackUrls = new WeakMap<object, string>();

type ReleaseAsset = {
  name?: string;
  browser_download_url?: string;
  url?: string;
  platform?: string | null;
  arch?: string | null;
};

type GitHubLatestRelease = {
  tag_name?: string;
  html_url?: string;
  published_at?: string;
  body?: string;
  assets?: ReleaseAsset[];
};

type ParsedVersion = {
  major: number;
  minor: number;
  patch: number;
  prerelease: (string | number)[];
};

const parseVersion = (raw: string): ParsedVersion | null => {
  const cleaned = raw.trim().replace(/^v/i, '');
  const [withoutBuild] = cleaned.split('+');
  const dash = withoutBuild.indexOf('-');
  const core = dash >= 0 ? withoutBuild.slice(0, dash) : withoutBuild;
  const prereleaseRaw = dash >= 0 ? withoutBuild.slice(dash + 1) : '';
  const match = /^(\d+)\.(\d+)(?:\.(\d+))?$/.exec(core);
  if (!match) {
    return null;
  }
  return {
    major: Number.parseInt(match[1], 10),
    minor: Number.parseInt(match[2], 10),
    patch: Number.parseInt(match[3] ?? '0', 10),
    prerelease: prereleaseRaw
      ? prereleaseRaw
          .split('.')
          .map((part) =>
            /^\d+$/.test(part) ? Number.parseInt(part, 10) : part,
          )
      : [],
  };
};

const comparePrerelease = (
  a: (string | number)[],
  b: (string | number)[],
): number => {
  if (a.length === 0 && b.length === 0) {
    return 0;
  }
  if (a.length === 0) {
    return 1;
  }
  if (b.length === 0) {
    return -1;
  }
  const length = Math.max(a.length, b.length);
  for (let i = 0; i < length; i++) {
    const left = a[i];
    const right = b[i];
    if (left === undefined) {
      return -1;
    }
    if (right === undefined) {
      return 1;
    }
    if (left === right) {
      continue;
    }
    const leftNumeric = typeof left === 'number';
    const rightNumeric = typeof right === 'number';
    if (leftNumeric && rightNumeric) {
      return left > right ? 1 : -1;
    }
    if (leftNumeric) {
      return -1;
    }
    if (rightNumeric) {
      return 1;
    }
    return String(left) < String(right) ? -1 : 1;
  }
  return 0;
};

export const isNewerVersion = (candidate: string, current: string): boolean => {
  const a = parseVersion(candidate);
  const b = parseVersion(current);
  if (!a || !b) {
    return false;
  }
  for (const key of ['major', 'minor', 'patch'] as const) {
    if (a[key] > b[key]) {
      return true;
    }
    if (a[key] < b[key]) {
      return false;
    }
  }
  return comparePrerelease(a.prerelease, b.prerelease) > 0;
};

const openDownloadUrl = async (url: string): Promise<void> => {
  const isAndroid =
    typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
  if (isAndroid && window.NuclearAndroid?.openExternalUrl) {
    window.NuclearAndroid.openExternalUrl(url);
    return;
  }
  try {
    await openUrl(url);
  } catch {
    window.open(url, '_blank', 'noopener,noreferrer');
  }
};

type RuntimePlatformInfo = {
  os: string;
  arch: string;
  package_type: string;
};

const normalizePlatform = (value?: string | null): string | null => {
  const lower = (value ?? '').trim().toLowerCase();
  if (!lower) {
    return null;
  }
  if (lower === 'windows' || lower === 'win' || lower === 'win32') {
    return 'windows';
  }
  if (
    lower === 'macos' ||
    lower === 'mac' ||
    lower === 'darwin' ||
    lower === 'osx'
  ) {
    return 'macos';
  }
  if (lower === 'linux') {
    return 'linux';
  }
  if (lower === 'android') {
    return 'android';
  }
  return lower;
};

const normalizeArch = (value?: string | null): string | null => {
  const lower = (value ?? '').trim().toLowerCase();
  if (!lower) {
    return null;
  }
  if (lower === 'aarch64' || lower === 'arm64') {
    return 'arm64';
  }
  if (lower === 'x86_64' || lower === 'x64' || lower === 'amd64') {
    return 'x86_64';
  }
  return lower;
};

const assetUrl = (asset: ReleaseAsset): string =>
  (asset.browser_download_url ?? asset.url ?? '').trim();

const assetMatchesPlatform = (
  asset: ReleaseAsset,
  platform: RuntimePlatformInfo,
): boolean => {
  if (!asset.platform) {
    return true;
  }
  const assetPlatform = normalizePlatform(asset.platform);
  const target = normalizePlatform(platform.os);
  return !assetPlatform || !target || assetPlatform === target;
};

const assetMatchesArch = (
  asset: ReleaseAsset,
  platform: RuntimePlatformInfo,
): boolean => {
  if (!asset.arch) {
    return true;
  }
  const assetArch = normalizeArch(asset.arch);
  const target = normalizeArch(platform.arch);
  return !assetArch || !target || assetArch === target;
};

const pickBestReleaseAsset = (
  assets: ReleaseAsset[],
  platform: RuntimePlatformInfo,
): ReleaseAsset | undefined => {
  const compatible = assets.filter(
    (asset) =>
      assetUrl(asset) &&
      assetMatchesPlatform(asset, platform) &&
      assetMatchesArch(asset, platform),
  );
  const pool = compatible.length > 0 ? compatible : assets;
  const byExt = (
    ext: string,
    filterFn?: (asset: ReleaseAsset, lowerName: string) => boolean,
  ) =>
    pool.find((asset) => {
      const lower = (asset.name ?? '').toLowerCase();
      return lower.endsWith(ext) && (filterFn ? filterFn(asset, lower) : true);
    });

  if (platform.os === 'android') {
    return byExt('.apk');
  }

  const isArm = normalizeArch(platform.arch) === 'arm64';
  const matchesArch = (asset: ReleaseAsset, lowerName: string) => {
    if (asset.arch) {
      return assetMatchesArch(asset, platform);
    }
    return isArm
      ? /arm64|aarch64/.test(lowerName)
      : !/arm64|aarch64/.test(lowerName);
  };

  if (platform.os === 'windows') {
    return (
      byExt('.exe', matchesArch) ??
      byExt('.msi', matchesArch) ??
      byExt('.exe') ??
      byExt('.msi')
    );
  }

  if (platform.os === 'macos') {
    return byExt('.dmg', matchesArch) ?? byExt('.dmg');
  }

  if (platform.package_type === 'deb') {
    return byExt('.deb', matchesArch) ?? byExt('.appimage', matchesArch);
  }
  if (platform.package_type === 'rpm') {
    return byExt('.rpm', matchesArch) ?? byExt('.appimage', matchesArch);
  }
  return byExt('.appimage', matchesArch);
};

const platformFromRuntime = async (): Promise<RuntimePlatformInfo> => {
  const isAndroid =
    typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
  return (
    (await invoke<RuntimePlatformInfo>('get_runtime_platform').catch(
      () => null,
    )) ?? {
      os: isAndroid
        ? 'android'
        : typeof navigator !== 'undefined' && /Win/i.test(navigator.userAgent)
          ? 'windows'
          : typeof navigator !== 'undefined' && /Mac/i.test(navigator.userAgent)
            ? 'macos'
            : 'linux',
      arch: 'x86_64',
      package_type: isAndroid ? 'apk' : 'appimage',
    }
  );
};

const createExternalUpdate = (
  version: string,
  date: string,
  body: string,
  downloadUrl: string,
): Update => {
  const isAndroid =
    typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
  const syntheticUpdate = {
    version,
    currentVersion: CURRENT_RELEASE_VERSION,
    date,
    body,
    downloadAndInstall: async () => {
      await openDownloadUrl(downloadUrl);
      toast.info(
        isAndroid
          ? `Downloading Nuclear v${version} APK...`
          : `Opening Nuclear v${version} download...`,
      );
    },
  } as unknown as Update;

  externalFallbackUpdates.add(syntheticUpdate);
  externalFallbackUrls.set(syntheticUpdate, downloadUrl);
  return syntheticUpdate;
};

const isBackendUpdateConfigured = (): boolean => {
  if (isBackendApiEnabled()) {
    return true;
  }
  const configured = getSetting(BACKEND_API_URL_SETTING);
  return typeof configured === 'string' && configured.trim().length > 0;
};

export const pickDesktopReleaseDownloadUrl = (
  release: DesktopRelease,
  platform: RuntimePlatformInfo,
): string | null => {
  if (release.download) {
    const download: ReleaseAsset = {
      name: release.download.name,
      url: release.download.url,
      platform: release.download.platform,
      arch: release.download.arch,
    };
    if (
      assetUrl(download) &&
      assetMatchesPlatform(download, platform) &&
      assetMatchesArch(download, platform)
    ) {
      return assetUrl(download);
    }
  }
  const assets: ReleaseAsset[] = release.assets.map((asset) => ({
    name: asset.name,
    url: asset.url,
    platform: asset.platform,
    arch: asset.arch,
  }));
  const preferred = pickBestReleaseAsset(assets, platform);
  const preferredUrl = preferred ? assetUrl(preferred) : '';
  if (preferredUrl) {
    return preferredUrl;
  }
  if (release.download) {
    const downloadUrl = assetUrl({
      url: release.download.url,
      browser_download_url: release.download.url,
    });
    if (downloadUrl) {
      return downloadUrl;
    }
  }
  const fallback = assets.find((asset) => assetUrl(asset));
  return fallback ? assetUrl(fallback) : null;
};

const checkBackendDesktopRelease = async (
  platform: RuntimePlatformInfo,
): Promise<Update | null> => {
  const backendPlatform = normalizePlatform(platform.os);
  if (
    backendPlatform !== 'linux' &&
    backendPlatform !== 'windows' &&
    backendPlatform !== 'macos'
  ) {
    throw new Error(`Unsupported desktop platform: ${platform.os}`);
  }
  const release = await getLatestDesktopRelease(backendPlatform, platform.arch);
  const rawVersion = release.version.trim() || release.tag.trim();
  const version = rawVersion.replace(/^v/i, '');
  if (!version || !isNewerVersion(version, CURRENT_RELEASE_VERSION)) {
    return null;
  }
  const downloadUrl = pickDesktopReleaseDownloadUrl(release, platform);
  if (!downloadUrl) {
    throw new Error(
      `No download available for ${backendPlatform}/${platform.arch}`,
    );
  }
  return createExternalUpdate(
    version,
    release.publishedAt ?? '',
    '',
    downloadUrl,
  );
};

const checkGitHubReleaseFallback = async (): Promise<Update | null> => {
  const response = await fetch(GITHUB_LATEST_RELEASE_URL, {
    headers: { Accept: 'application/vnd.github+json' },
  });
  if (!response.ok) {
    return null;
  }
  const release = (await response.json()) as GitHubLatestRelease;
  const tag = release.tag_name ?? '';
  if (!tag || !isNewerVersion(tag, CURRENT_RELEASE_VERSION)) {
    return null;
  }

  const version = tag.replace(/^v/i, '');
  const assets = release.assets ?? [];
  const platform = await platformFromRuntime();
  const preferredAsset = pickBestReleaseAsset(assets, platform);
  const downloadUrl =
    (preferredAsset ? assetUrl(preferredAsset) : '') ||
    release.html_url ||
    'https://github.com/sonariumapp/sonarium-desktop/releases/latest';
  return createExternalUpdate(
    version,
    release.published_at ?? '',
    release.body ?? '',
    downloadUrl,
  );
};

type UpdaterState = {
  isUpdateAvailable: boolean;
  updateInfo: Update | null;
  lastChecked: Date | null;
  isChecking: boolean;
  isDownloading: boolean;
  isInstalling: boolean;
  isReadyToRestart: boolean;
  downloadProgress: number;
  error: string | null;
  checkForUpdate: () => Promise<void>;
  downloadUpdate: () => Promise<void>;
  restartToUpdate: () => Promise<void>;
};

export const useUpdaterStore = create<UpdaterState>((set, get) => ({
  isUpdateAvailable: false,
  updateInfo: null,
  lastChecked: null,
  isChecking: false,
  isDownloading: false,
  isInstalling: false,
  isReadyToRestart: false,
  downloadProgress: 0,
  error: null,

  checkForUpdate: async () => {
    const checkEnabled = getSetting('core.updates.checkForUpdates');
    if (checkEnabled === false) {
      return;
    }

    set({ isChecking: true, error: null });
    const isTestEnv = import.meta.env.MODE === 'test';

    let tauriCheckError: unknown = null;
    let update: Update | null = null;
    const isAndroid =
      typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
    const useBackend = !isAndroid && isBackendUpdateConfigured();

    if (isTestEnv && !useBackend) {
      try {
        update = await check();
      } catch (error) {
        tauriCheckError = error;
      }
    } else {
      try {
        if (useBackend) {
          try {
            const platform = await platformFromRuntime();
            update = await checkBackendDesktopRelease(platform);
          } catch (backendError) {
            Logger.updates.warn(
              `Backend update check failed, falling back to GitHub: ${errorMessage(backendError)}`,
            );
            update = await checkGitHubReleaseFallback();
          }
        } else {
          update = await checkGitHubReleaseFallback();
        }
      } catch (fallbackError) {
        tauriCheckError = fallbackError;
      }
    }

    if (tauriCheckError) {
      const message = errorMessage(tauriCheckError);
      Logger.updates.error(`Failed to check for updates: ${message}`);
      set({
        isChecking: false,
        lastChecked: new Date(),
        error: message,
      });
      return;
    }

    set({
      isUpdateAvailable: update !== null,
      updateInfo: update,
      lastChecked: new Date(),
      isChecking: false,
      error: null,
    });

    if (
      update !== null &&
      (!externalFallbackUpdates.has(update) || !isAndroid)
    ) {
      const autoInstall = getSetting('core.updates.autoInstall');
      if (autoInstall === true) {
        await get().downloadUpdate();
      }
    }
  },

  downloadUpdate: async () => {
    const { updateInfo } = get();
    if (!updateInfo) {
      return;
    }

    set({ isDownloading: true, downloadProgress: 0, error: null });
    if (externalFallbackUpdates.has(updateInfo)) {
      const isAndroid =
        typeof navigator !== 'undefined' &&
        /Android/i.test(navigator.userAgent);
      const url = externalFallbackUrls.get(updateInfo);

      if (isAndroid && url && window.NuclearAndroid?.downloadAndInstallApk) {
        try {
          window.NuclearAndroid.downloadAndInstallApk(url);
        } catch (error) {
          const message = errorMessage(error);
          Logger.updates.error(`Failed to start APK update: ${message}`);
          set({ isDownloading: false, isInstalling: false, error: message });
        }
        return;
      }

      let unlisten: (() => void) | undefined;
      try {
        if (!isAndroid && url) {
          const lowerUrl = url.toLowerCase();
          if (lowerUrl.endsWith('.exe')) {
            unlisten = await listen<number>('appimage-update-progress', (e) => {
              set({ downloadProgress: e.payload });
            }).catch(() => undefined);
            const launched = await invoke<boolean>('self_update_windows', {
              url,
            }).catch(() => false);
            if (launched === true) {
              return;
            }
          } else if (lowerUrl.endsWith('.dmg')) {
            unlisten = await listen<number>('appimage-update-progress', (e) => {
              set({ downloadProgress: e.payload });
            }).catch(() => undefined);
            const opened = await invoke<boolean>('self_update_macos', {
              url,
            }).catch(() => false);
            if (opened === true) {
              toast.success(
                `Downloaded Nuclear v${updateInfo.version} — drag Nuclear to Applications in the opened installer`,
              );
              return;
            }
          } else if (lowerUrl.endsWith('.appimage')) {
            unlisten = await listen<number>('appimage-update-progress', (e) => {
              set({ downloadProgress: e.payload });
            }).catch(() => undefined);
            const updatedInPlace = await invoke<boolean>(
              'self_update_appimage',
              { url },
            ).catch(() => false);
            if (updatedInPlace === true) {
              toast.success(
                `Updated AppImage to v${updateInfo.version} — click Restart to apply`,
              );
              set({
                isDownloading: false,
                isInstalling: false,
                isReadyToRestart: true,
                downloadProgress: 100,
              });
              return;
            }
          }
        }
        await updateInfo.downloadAndInstall();
      } catch (error) {
        const message = errorMessage(error);
        Logger.updates.error(`Failed to open update download: ${message}`);
        set({ error: message });
      } finally {
        unlisten?.();
        set({ isDownloading: false, isInstalling: false });
      }
      return;
    }

    let totalSize = 0;
    let downloadedSize = 0;
    try {
      await updateInfo.downloadAndInstall((event) => {
        if (event.event === 'Started' && event.data.contentLength) {
          totalSize = event.data.contentLength;
          set({ downloadProgress: 0 });
        } else if (event.event === 'Progress') {
          downloadedSize += event.data.chunkLength;
          const percentage =
            totalSize > 0 ? Math.round((downloadedSize / totalSize) * 100) : 0;
          set({ downloadProgress: percentage });
        } else if (event.event === 'Finished') {
          set({
            isDownloading: false,
            isInstalling: false,
            isReadyToRestart: true,
            downloadProgress: 100,
          });
        }
      });
    } catch (error) {
      const message = errorMessage(error);
      Logger.updates.error(`Failed to download/install update: ${message}`);
      set({
        isDownloading: false,
        isInstalling: false,
        error: message,
      });
    }
  },

  restartToUpdate: async () => {
    try {
      const relaunched = await invoke<boolean>('relaunch_appimage').catch(
        () => false,
      );
      if (relaunched === true) {
        return;
      }
      await relaunch();
    } catch (error) {
      await reportError('updates', {
        userMessage: 'Failed to restart for update',
        error,
      });
      set({ error: errorMessage(error) });
    }
  },
}));

if (typeof window !== 'undefined') {
  window.__NUCLEAR_UPDATE_PROGRESS__ = (
    pct: number,
    status: string,
    message: string,
  ) => {
    if (status === 'downloading') {
      useUpdaterStore.setState({
        isDownloading: true,
        downloadProgress: pct,
        error: null,
      });
    } else if (status === 'permission') {
      toast.info(
        message || 'Allow installing updates once, then return to Nuclear',
      );
      useUpdaterStore.setState({ isDownloading: false, downloadProgress: 100 });
    } else if (status === 'installing') {
      toast.success('Installing update...');
      useUpdaterStore.setState({ isDownloading: false, downloadProgress: 100 });
    } else if (status === 'error') {
      toast.error(`Update failed: ${message || 'Download error'}`);
      useUpdaterStore.setState({
        isDownloading: false,
        error: message || 'Download failed',
      });
    }
  };
}
