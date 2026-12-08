import { getSetting, setSetting } from '../stores/settingsStore';

export type ThemeMode = 'system' | 'light' | 'dark';

export const THEME_MODE_SETTING = 'theme.mode';
export const LEGACY_DARK_SETTING = 'theme.dark';

export const getSystemPrefersDark = (): boolean => {
  if (
    typeof window === 'undefined' ||
    typeof window.matchMedia !== 'function'
  ) {
    return false;
  }
  try {
    return window.matchMedia('(prefers-color-scheme: dark)').matches === true;
  } catch {
    return false;
  }
};

export const resolveEffectiveDark = (mode: ThemeMode | undefined): boolean => {
  if (mode === 'dark') {
    return true;
  }
  if (mode === 'light') {
    return false;
  }
  // 'system' (the default when the user has not chosen a theme) follows the
  // OS dark/light setting.
  return getSystemPrefersDark();
};

export const getEffectiveDark = (): boolean =>
  resolveEffectiveDark(
    getSetting(`core.${THEME_MODE_SETTING}`) as ThemeMode | undefined,
  );

/** Explicit user override via the top-bar toggle; persists both settings. */
export const setExplicitThemeMode = (isDark: boolean): void => {
  void setSetting(`core.${THEME_MODE_SETTING}`, isDark ? 'dark' : 'light');
  void setSetting(`core.${LEGACY_DARK_SETTING}`, isDark);
};
