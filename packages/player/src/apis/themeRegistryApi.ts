import {
  AdvancedThemeSchema,
  MarketplaceThemeRegistrySchema,
} from '@nuclearplayer/themes';

import { ApiClient } from './ApiClient';

class ThemeRegistryApi extends ApiClient {
  constructor() {
    // GitCafe is the primary forge; GitHub is the mirror and the fallback.
    // raw.githubusercontent revalidates in ~5 minutes, unlike jsDelivr.
    super([
      {
        name: 'git.cafe',
        url: (path) => {
          const url = new URL(
            'https://git.cafe/api/repos/sonariumapp/sonarium-themes/raw',
          );
          url.searchParams.set('ref', 'master');
          url.searchParams.set('path', path.replace(/^\/+/, ''));
          return url.toString();
        },
      },
      {
        name: 'github',
        url: (path) =>
          `https://raw.githubusercontent.com/sonariumapp/sonarium-themes/master${path}`,
      },
    ]);
  }

  async getThemes() {
    const registry = await this.fetch(
      '/v2/themes.json',
      MarketplaceThemeRegistrySchema,
    );
    return registry.themes;
  }

  async getThemeFile(path: string) {
    return this.fetch(`/${path}`, AdvancedThemeSchema);
  }
}

export const themeRegistryApi = new ThemeRegistryApi();
