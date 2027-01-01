import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { check, Update } from '@tauri-apps/plugin-updater';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { useSettingsStore } from './settingsStore';
import { isNewerVersion, useUpdaterStore } from './updaterStore';

vi.mock('@tauri-apps/plugin-updater', () => ({
  check: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-opener', () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue({
    os: 'linux',
    arch: 'x86_64',
    package_type: 'appimage',
  }),
}));

const jsonResponse = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

const enableBackend = () => {
  useSettingsStore.setState({
    values: {
      ...useSettingsStore.getState().values,
      'core.integrations.backend.enabled': true,
    },
  });
};

describe('useUpdaterStore', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSettingsStore.setState({ values: {}, definitions: {}, loaded: true });
    vi.mocked(invoke).mockResolvedValue({
      os: 'linux',
      arch: 'x86_64',
      package_type: 'appimage',
    });
    useUpdaterStore.setState({
      isUpdateAvailable: false,
      updateInfo: null,
      lastChecked: null,
      isChecking: false,
      error: null,
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  describe('isNewerVersion', () => {
    it('compares stable and prerelease versions', () => {
      expect(isNewerVersion('1.0.0-beta.2', '1.0.0-beta.1')).toBe(true);
      expect(isNewerVersion('1.0.0', '1.0.0-beta.1')).toBe(true);
      expect(isNewerVersion('1.0.0-beta.1', '1.0.0-beta.1')).toBe(false);
      expect(isNewerVersion('1.0.0-beta.10', '1.0.0-beta.2')).toBe(true);
      expect(isNewerVersion('1.0.0-alpha', '1.0.0-beta')).toBe(false);
      expect(isNewerVersion('1.0.0-beta.1.1', '1.0.0-beta.1')).toBe(true);
      expect(isNewerVersion('v1.1.0', '1.0.0-beta.1')).toBe(true);
      expect(isNewerVersion('1.0.0-beta.1', '1.0.0')).toBe(false);
    });
  });

  describe('backend desktop release updates', () => {
    it('prefers the backend release asset and opens its url', async () => {
      enableBackend();
      const fetchMock = vi.fn().mockResolvedValue(
        jsonResponse({
          version: '1.0.0-beta.2',
          tag: 'v1.0.0-beta.2',
          prerelease: true,
          published_at: '2026-12-30T12:00:00Z',
          download: {
            name: 'sonarium-linux-x86_64.AppImage',
            url: 'https://cdn.sonarium.app/download.AppImage',
            size: 100,
            sha256: 'abc',
          },
          assets: [
            {
              name: 'sonarium-windows-x86_64.exe',
              url: 'https://cdn.sonarium.app/win.exe',
            },
            {
              name: 'sonarium-linux-x86_64.AppImage',
              url: 'https://cdn.sonarium.app/linux.AppImage',
              platform: 'linux',
              arch: 'x86_64',
            },
          ],
        }),
      );
      vi.stubGlobal('fetch', fetchMock);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.isUpdateAvailable).toBe(true);
      expect(state.updateInfo?.version).toBe('1.0.0-beta.2');
      expect(state.error).toBe(null);
      expect(fetchMock).toHaveBeenCalledTimes(1);
      const requested = new URL(fetchMock.mock.calls[0]?.[0] as string);
      expect(requested.pathname).toBe('/v1/releases/desktop/latest');
      expect(requested.searchParams.get('platform')).toBe('linux');
      expect(requested.searchParams.get('arch')).toBe('x86_64');

      await state.updateInfo?.downloadAndInstall();
      expect(openUrl).toHaveBeenCalledWith(
        'https://cdn.sonarium.app/download.AppImage',
      );
    });

    it('selects a matching asset when download is absent', async () => {
      enableBackend();
      const fetchMock = vi.fn().mockResolvedValue(
        jsonResponse({
          version: '1.0.0-beta.2',
          tag: 'v1.0.0-beta.2',
          prerelease: true,
          download: null,
          assets: [
            {
              name: 'sonarium-windows-x86_64.exe',
              url: 'https://cdn.sonarium.app/win.exe',
            },
            {
              name: 'sonarium-linux-x86_64.AppImage',
              url: 'https://cdn.sonarium.app/linux.AppImage',
              platform: 'linux',
              arch: 'x86_64',
            },
            {
              name: 'sonarium-linux-arm64.tar.gz',
              url: 'https://cdn.sonarium.app/linux-arm.tar.gz',
            },
          ],
        }),
      );
      vi.stubGlobal('fetch', fetchMock);

      await useUpdaterStore.getState().checkForUpdate();

      expect(useUpdaterStore.getState().updateInfo?.version).toBe(
        '1.0.0-beta.2',
      );
      await useUpdaterStore.getState().updateInfo?.downloadAndInstall();
      expect(openUrl).toHaveBeenCalledWith(
        'https://cdn.sonarium.app/linux.AppImage',
      );
    });

    it('reports up to date without falling back to github', async () => {
      enableBackend();
      const fetchMock = vi.fn().mockResolvedValue(
        jsonResponse({
          version: '1.0.0-beta.1',
          tag: 'v1.0.0-beta.1',
          prerelease: true,
          assets: [],
        }),
      );
      vi.stubGlobal('fetch', fetchMock);

      await useUpdaterStore.getState().checkForUpdate();

      expect(useUpdaterStore.getState().isUpdateAvailable).toBe(false);
      expect(useUpdaterStore.getState().error).toBe(null);
      expect(fetchMock).toHaveBeenCalledTimes(1);
    });

    it('falls back to github only when the backend is unavailable', async () => {
      enableBackend();
      const fetchMock = vi
        .fn()
        .mockResolvedValueOnce(
          jsonResponse(
            { error: { code: 'not_found', message: 'missing' } },
            404,
          ),
        )
        .mockResolvedValueOnce(
          jsonResponse({
            tag_name: 'v1.0.0-beta.2',
            html_url:
              'https://github.com/sonariumapp/sonarium-desktop/releases',
            assets: [],
          }),
        );
      vi.stubGlobal('fetch', fetchMock);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.isUpdateAvailable).toBe(true);
      expect(state.updateInfo?.version).toBe('1.0.0-beta.2');
      expect(fetchMock).toHaveBeenCalledTimes(2);
      expect(new URL(fetchMock.mock.calls[1]?.[0] as string).hostname).toBe(
        'api.github.com',
      );
    });
  });

  describe('initial state', () => {
    it('starts with no update available', () => {
      const state = useUpdaterStore.getState();
      expect(state.isUpdateAvailable).toBe(false);
      expect(state.updateInfo).toBe(null);
      expect(state.lastChecked).toBe(null);
      expect(state.isChecking).toBe(false);
      expect(state.error).toBe(null);
    });
  });

  describe('checkForUpdate', () => {
    it('sets isChecking to true while checking', async () => {
      vi.mocked(check).mockImplementation(
        () =>
          new Promise((resolve) => {
            setTimeout(() => resolve(null), 10);
          }),
      );

      const checkPromise = useUpdaterStore.getState().checkForUpdate();
      expect(useUpdaterStore.getState().isChecking).toBe(true);
      await checkPromise;
      expect(useUpdaterStore.getState().isChecking).toBe(false);
    });

    it('sets updateAvailable to false when no update', async () => {
      vi.mocked(check).mockResolvedValue(null);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.isUpdateAvailable).toBe(false);
      expect(state.updateInfo).toBe(null);
      expect(state.lastChecked).toBeInstanceOf(Date);
      expect(state.error).toBe(null);
    });

    it('sets updateAvailable to true when update exists', async () => {
      const mockUpdate = {
        version: '1.2.3',
        date: '2025-12-30',
        body: 'New features!',
      } as unknown as Update;

      vi.mocked(check).mockResolvedValue(mockUpdate);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.isUpdateAvailable).toBe(true);
      expect(state.updateInfo).toBe(mockUpdate);
      expect(state.lastChecked).toBeInstanceOf(Date);
      expect(state.error).toBe(null);
    });

    it('stores error when check fails', async () => {
      const error = new Error('Network error');
      vi.mocked(check).mockRejectedValue(error);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.isChecking).toBe(false);
      expect(state.lastChecked).toBeInstanceOf(Date);
      expect(state.error).toEqual('Network error');
      expect(state.isUpdateAvailable).toBe(false);
      expect(state.updateInfo).toBe(null);
    });

    it('clears error on successful check', async () => {
      useUpdaterStore.setState({ error: 'Previous error' });

      vi.mocked(check).mockResolvedValue(null);

      await useUpdaterStore.getState().checkForUpdate();

      const state = useUpdaterStore.getState();
      expect(state.error).toBe(null);
    });
  });
});
