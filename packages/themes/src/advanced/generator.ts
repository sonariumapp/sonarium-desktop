import type { AdvancedTheme } from './schema';

const escapeValue = (v: string) => v.replace(/\n/g, ' ').trim();

const toDecls = (vars?: Record<string, string>) =>
  Object.entries(vars ?? {})
    .map(([k, v]) => `--${k}: ${escapeValue(v)};`)
    .join(' ');

export function generateAdvancedThemeCSS(theme: AdvancedTheme): string {
  const light = toDecls(theme.vars);
  const dark = toDecls(theme.dark);

  const parts: string[] = [];
  if (light && !dark) {
    // A single-palette theme has no dark block. Applying its vars only to the
    // light selector made it vanish in dark mode and fall back to stock colors,
    // which looked like the theme had not been applied at all.
    parts.push(`:root{${light}}`);
  } else {
    if (light) {
      parts.push(`:root:not([data-theme='dark']){${light}}`);
    }
    if (dark) {
      parts.push(`[data-theme='dark']{${dark}}`);
    }
  }
  return parts.join('\n');
}
