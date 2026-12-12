import { generateAdvancedThemeCSS } from './advanced/generator';
import { parseAdvancedTheme } from './advanced/parse';
import {
  AdvancedTheme,
  AdvancedThemeSchema,
  MarketplaceTheme,
  MarketplaceThemeRegistrySchema,
  MarketplaceThemeSchema,
} from './advanced/schema';
import { BUILTIN_BASIC_THEME_IDS, DEFAULT_THEME_ID } from './basic';

import './basic/aurora.css';
import './basic/ember.css';
import './basic/lagoon.css';
import './basic/arctic-moss.css';
import './basic/spotify.css';
import './basic/apple-music.css';

export type ThemeModeSupport = 'light' | 'dark';

export type BasicThemeMeta = {
  id: string;
  name: string;
  palette: [string, string, string, string];
  modes: ThemeModeSupport[];
};

const BUILT_INS: BasicThemeMeta[] = [
  {
    id: DEFAULT_THEME_ID,
    name: 'Default',
    modes: ['light', 'dark'],
    palette: [
      'oklch(0.8 0.12 5)',
      'oklch(0.92 0.036 7)',
      'oklch(0.5 0.1 5)',
      'oklch(0.22 0.03 5)',
    ],
  },
  {
    id: 'nuclear:aurora',
    name: 'Aurora',
    modes: ['dark'],
    palette: [
      'oklch(0.74 0.15 305)',
      'oklch(0.98 0.01 340)',
      'oklch(0.62 0.11 305)',
      'oklch(0.22 0.03 305)',
    ],
  },
  {
    id: 'nuclear:ember',
    name: 'Ember',
    modes: ['dark'],
    palette: [
      'oklch(0.76 0.14 30)',
      'oklch(0.97 0.02 70)',
      'oklch(0.64 0.10 30)',
      'oklch(0.22 0.03 20)',
    ],
  },
  {
    id: 'nuclear:lagoon',
    name: 'Lagoon',
    modes: ['dark'],
    palette: [
      'oklch(0.67 0.16 205)',
      'oklch(0.985 0.018 210)',
      'oklch(0.55 0.12 205)',
      'oklch(0.20 0.025 205)',
    ],
  },
  {
    id: 'nuclear:arctic-moss',
    name: 'Moss',
    modes: ['dark'],
    palette: [
      'oklch(0.70 0.12 175)',
      'oklch(0.97 0.008 200)',
      'oklch(0.58 0.09 175)',
      'oklch(0.20 0.02 175)',
    ],
  },
  {
    id: 'nuclear:spotify',
    name: 'Spotify',
    modes: ['light', 'dark'],
    palette: ['#121212', '#1db954', '#181818', '#ffffff'],
  },
  {
    id: 'nuclear:apple-music',
    name: 'Apple Music',
    modes: ['light', 'dark'],
    palette: ['#f5f5f7', '#fa233b', '#ffffff', '#1d1d1f'],
  },
];

export function getBasicThemeModes(id: string): ThemeModeSupport[] {
  return BUILT_INS.find((theme) => theme.id === id)?.modes ?? ['light', 'dark'];
}

export function listBasicThemes(): BasicThemeMeta[] {
  const allowed = new Set<string>(BUILTIN_BASIC_THEME_IDS as readonly string[]);
  return BUILT_INS.filter((t) => allowed.has(t.id));
}

const withTransitionsSuspended = (changeTheme: () => void): void => {
  document.documentElement.setAttribute('data-transitions', 'suspended');
  changeTheme();
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      document.documentElement.removeAttribute('data-transitions');
    });
  });
};

export function setThemeId(id: string): void {
  withTransitionsSuspended(() => {
    document.documentElement.setAttribute('data-theme-id', id);
  });
}

export function setBasicTheme(id: string): void {
  setThemeId(id);
}

let adoptedThemeSheet: CSSStyleSheet | null = null;

const supportsAdoptedStyles = (): boolean =>
  typeof document !== 'undefined' &&
  typeof CSSStyleSheet !== 'undefined' &&
  'replaceSync' in CSSStyleSheet.prototype &&
  'adoptedStyleSheets' in document;

export function applyAdvancedTheme(theme: AdvancedTheme): void {
  const parsed = AdvancedThemeSchema.parse(theme);
  const css = generateAdvancedThemeCSS(parsed);
  withTransitionsSuspended(() => {
    if (supportsAdoptedStyles()) {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
      const others = Array.from(document.adoptedStyleSheets).filter(
        (candidate) => candidate !== adoptedThemeSheet,
      );
      document.adoptedStyleSheets = [...others, sheet];
      adoptedThemeSheet = sheet;
      document.getElementById('advanced-theme')?.remove();
      return;
    }
    let style = document.getElementById(
      'advanced-theme',
    ) as HTMLStyleElement | null;
    if (!style) {
      style = document.createElement('style');
      style.id = 'advanced-theme';
      document.head.appendChild(style);
    }
    style.textContent = css;
  });
}

export function clearAdvancedTheme(): void {
  withTransitionsSuspended(() => {
    if (adoptedThemeSheet) {
      document.adoptedStyleSheets = Array.from(
        document.adoptedStyleSheets,
      ).filter((candidate) => candidate !== adoptedThemeSheet);
      adoptedThemeSheet = null;
    }
    const style = document.getElementById('advanced-theme');
    if (style?.parentNode) {
      style.parentNode.removeChild(style);
    }
  });
}

export type { AdvancedTheme, MarketplaceTheme };
export {
  AdvancedThemeSchema,
  BUILTIN_BASIC_THEME_IDS,
  DEFAULT_THEME_ID,
  MarketplaceThemeRegistrySchema,
  MarketplaceThemeSchema,
};
export { parseAdvancedTheme };
