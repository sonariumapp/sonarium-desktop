import { useEffect, useState } from 'react';

import { getBasicThemeModes } from '@nuclearplayer/themes';

import {
  getSystemPrefersDark,
  LEGACY_DARK_SETTING,
  setExplicitThemeMode,
  THEME_MODE_SETTING,
  type ThemeMode,
} from '../services/themePreference';
import { setSetting, useSettingsStore } from '../stores/settingsStore';
import { useThemeStore } from '../stores/themeStore';
import { useCoreSetting } from './useCoreSetting';

/**
 * Resolves the effective dark mode from the `theme.mode` setting:
 * - 'system' (the default when the user has not chosen a theme) follows the
 *   OS dark/light setting and reacts live to OS changes.
 * - 'light' / 'dark' are explicit user overrides (the top-bar moon toggle,
 *   or the Appearance section of the settings modal).
 */
export const useEffectiveDarkMode = () => {
  const [mode] = useCoreSetting<ThemeMode>(THEME_MODE_SETTING);
  const resolvedMode: ThemeMode = mode ?? 'system';
  const activeTheme = useThemeStore((state) => state.activeTheme);
  const themeForcesDark =
    activeTheme.type === 'basic' &&
    !getBasicThemeModes(activeTheme.id).includes('light');

  // One-time migration: users who explicitly toggled dark before
  // `theme.mode` existed keep their explicit choice instead of being
  // silently switched to follow-the-system.
  const settingsLoaded = useSettingsStore((state) => state.loaded);
  const storedMode = useSettingsStore(
    (state) => state.values[`core.${THEME_MODE_SETTING}`],
  );
  const storedLegacyDark = useSettingsStore(
    (state) => state.values[`core.${LEGACY_DARK_SETTING}`],
  );
  useEffect(() => {
    if (!settingsLoaded || storedMode !== undefined) {
      return;
    }
    if (storedLegacyDark === true || storedLegacyDark === false) {
      void setSetting(
        `core.${THEME_MODE_SETTING}`,
        storedLegacyDark ? 'dark' : 'light',
      );
    }
  }, [settingsLoaded, storedMode, storedLegacyDark]);

  const [systemDark, setSystemDark] = useState(getSystemPrefersDark);

  useEffect(() => {
    if (resolvedMode !== 'system') {
      return;
    }
    if (
      typeof window === 'undefined' ||
      typeof window.matchMedia !== 'function'
    ) {
      return;
    }
    let query: MediaQueryList;
    try {
      query = window.matchMedia('(prefers-color-scheme: dark)');
    } catch {
      return;
    }
    if (!query || typeof query.addEventListener !== 'function') {
      return;
    }
    setSystemDark(query.matches === true);
    const onChange = (event: MediaQueryListEvent) => {
      setSystemDark(event.matches === true);
    };
    query.addEventListener('change', onChange);
    return () => query.removeEventListener('change', onChange);
  }, [resolvedMode]);

  const effectiveIsDark =
    themeForcesDark ||
    (resolvedMode === 'system' ? systemDark : resolvedMode === 'dark');

  useEffect(() => {
    try {
      if (resolvedMode === 'system') {
        localStorage.removeItem('nuclear.theme');
      } else {
        localStorage.setItem('nuclear.theme', resolvedMode);
      }
    } catch {
      // localStorage can be unavailable; the inline pre-paint script just
      // falls back to the system preference.
    }
  }, [resolvedMode]);

  const setExplicitMode = (isDark: boolean) => {
    setExplicitThemeMode(isDark);
  };

  const setMode = (next: ThemeMode) => {
    if (next === 'system') {
      void setSetting(`core.${THEME_MODE_SETTING}`, 'system');
      void setSetting(`core.${LEGACY_DARK_SETTING}`, getSystemPrefersDark());
      return;
    }
    setExplicitThemeMode(next === 'dark');
  };

  return { mode: resolvedMode, effectiveIsDark, setExplicitMode, setMode };
};
