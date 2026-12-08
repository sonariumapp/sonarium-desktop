import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { registerBuiltInCoreSettings } from '../services/coreSettings';
import {
  getSetting,
  initializeSettingsStore,
  setSetting,
  useSettingsStore,
} from '../stores/settingsStore';
import { resetInMemoryTauriStore } from '../test/utils/inMemoryTauriStore';
import { useEffectiveDarkMode } from './useEffectiveDarkMode';

type MediaQueryListener = (event: { matches: boolean }) => void;

const mediaState = { matches: false };
const mediaListeners = new Set<MediaQueryListener>();

const installMatchMedia = () => {
  (window as unknown as { matchMedia: unknown }).matchMedia = vi
    .fn()
    .mockImplementation((query: string) => ({
      matches: mediaState.matches,
      media: query,
      addEventListener: (_: string, listener: MediaQueryListener) => {
        mediaListeners.add(listener);
      },
      removeEventListener: (_: string, listener: MediaQueryListener) => {
        mediaListeners.delete(listener);
      },
      addListener: vi.fn(),
      removeListener: vi.fn(),
    }));
};

const emitSystemDark = (matches: boolean) => {
  mediaState.matches = matches;
  act(() => {
    for (const listener of mediaListeners) {
      listener({ matches });
    }
  });
};

describe('useEffectiveDarkMode', () => {
  beforeEach(() => {
    resetInMemoryTauriStore();
    useSettingsStore.setState({ definitions: {}, values: {}, loaded: false });
    mediaListeners.clear();
    mediaState.matches = false;
    installMatchMedia();
    document.documentElement.removeAttribute('data-theme');
  });

  it("defaults to 'system' and follows the OS dark setting live", async () => {
    await initializeSettingsStore();
    registerBuiltInCoreSettings();

    const { result } = renderHook(() => useEffectiveDarkMode());

    await waitFor(() => {
      expect(result.current.mode).toBe('system');
      expect(result.current.effectiveIsDark).toBe(false);
    });

    emitSystemDark(true);

    await waitFor(() => {
      expect(result.current.effectiveIsDark).toBe(true);
    });

    emitSystemDark(false);

    await waitFor(() => {
      expect(result.current.effectiveIsDark).toBe(false);
    });
  });

  it('an explicit dark mode overrides the OS setting', async () => {
    await initializeSettingsStore();
    registerBuiltInCoreSettings();
    await setSetting('core.theme.mode', 'dark');

    const { result } = renderHook(() => useEffectiveDarkMode());

    await waitFor(() => {
      expect(result.current.mode).toBe('dark');
      expect(result.current.effectiveIsDark).toBe(true);
    });

    // OS flips light while the user forced dark: stays dark.
    emitSystemDark(false);

    expect(result.current.effectiveIsDark).toBe(true);
  });

  it('setExplicitMode persists the theme mode and the legacy dark flag', async () => {
    await initializeSettingsStore();
    registerBuiltInCoreSettings();

    const { result } = renderHook(() => useEffectiveDarkMode());
    await waitFor(() => expect(result.current.mode).toBe('system'));

    act(() => result.current.setExplicitMode(true));

    await waitFor(() => {
      expect(getSetting('core.theme.mode')).toBe('dark');
      expect(getSetting('core.theme.dark')).toBe(true);
    });

    act(() => result.current.setExplicitMode(false));

    await waitFor(() => {
      expect(getSetting('core.theme.mode')).toBe('light');
      expect(getSetting('core.theme.dark')).toBe(false);
    });
  });

  it('migrates a pre-existing explicit dark toggle instead of switching to system', async () => {
    await initializeSettingsStore();
    registerBuiltInCoreSettings();
    // Simulate a user from before theme.mode existed who picked dark.
    await setSetting('core.theme.dark', true);
    useSettingsStore.setState({
      values: {
        ...useSettingsStore.getState().values,
        'core.theme.dark': true,
      },
      loaded: true,
    });

    renderHook(() => useEffectiveDarkMode());

    await waitFor(() => {
      expect(getSetting('core.theme.mode')).toBe('dark');
    });

    // OS is light, but the migrated explicit choice wins.
    emitSystemDark(false);
    expect(getSetting('core.theme.mode')).toBe('dark');
  });
});
