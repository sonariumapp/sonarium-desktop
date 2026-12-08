import { openUrl } from '@tauri-apps/plugin-opener';

import type { ShellHost } from '@nuclearplayer/plugin-sdk';

const ALLOWED_SCHEMES = new Set(['http:', 'https:', 'mailto:']);

export const shellHost: ShellHost = {
  async openExternal(url: string) {
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      throw new Error('Invalid URL');
    }
    if (!ALLOWED_SCHEMES.has(parsed.protocol)) {
      throw new Error(`Blocked URL scheme: ${parsed.protocol}`);
    }
    await openUrl(parsed.toString());
  },
};
