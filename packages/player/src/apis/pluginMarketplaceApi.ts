import { z } from 'zod';

import {
  inAppRuntime,
  verifySignedRegistry,
} from '../services/plugins/registrySigning';
import { ApiClient } from './ApiClient';

const PluginIconSchema = z
  .object({ type: z.literal('link'), link: z.string().min(1) })
  .strict();

const PluginCategorySchema = z.enum([
  'streaming',
  'metadata',
  'lyrics',
  'scrobbling',
  'dashboard',
  'playlists',
  'discovery',
  'other',
]);

const MarketplacePluginSchema = z.object({
  id: z.string().min(1),
  name: z.string().min(1),
  description: z.string(),
  author: z.string().min(1),
  repo: z.string().regex(/^[^/]+\/[^/]+$/),
  icon: PluginIconSchema.optional(),
  // TODO: Remove category after registry migration to categories
  category: PluginCategorySchema.optional(),
  categories: z.array(PluginCategorySchema).optional(),
  platforms: z.array(z.enum(['desktop', 'android'])).optional(),
  tags: z.array(z.string()).optional(),
  version: z.string().min(1).optional(),
  downloadUrl: z.url().optional(),
  sha256: z.string().optional(),
  addedAt: z.iso.datetime(),
});

const RegistrySchema = z.object({
  $schema: z.string().optional(),
  version: z.number(),
  plugins: z.array(MarketplacePluginSchema),
});

export type MarketplacePlugin = z.infer<typeof MarketplacePluginSchema>;

class PluginRegistryApi extends ApiClient {
  constructor() {
    // GitCafe is the primary forge; GitHub is the mirror and the fallback.
    // raw.githubusercontent revalidates in ~5 minutes, unlike jsDelivr.
    super([
      {
        name: 'git.cafe',
        url: (path) => {
          const url = new URL(
            'https://git.cafe/api/repos/sonariumapp/sonarium-plugins/raw',
          );
          url.searchParams.set('ref', 'master');
          url.searchParams.set('path', path.replace(/^\/+/, ''));
          return url.toString();
        },
      },
      {
        name: 'github',
        url: (path) =>
          `https://raw.githubusercontent.com/sonariumapp/sonarium-plugins/master${path}`,
      },
    ]);
  }

  async getPlugins(): Promise<MarketplacePlugin[]> {
    const { data: registry, text } = await this.fetchRaw(
      '/plugins.json',
      RegistrySchema,
    );
    // Only the app runtime has the Rust verifier. Browser dev and jsdom skip
    // the signature fetch instead of failing the whole store.
    if (inAppRuntime() && import.meta.env.MODE !== 'test') {
      const signature = await this.fetchText('/plugins.json.sig');
      // Refuse a registry that is not signed by the pinned Sonarium key before
      // trusting any downloadUrl or sha256 in it.
      await verifySignedRegistry(text, signature);
    }
    // Hide desktop-only plugins (e.g. floating mini player) on android.
    const isAndroid =
      typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent);
    return registry.plugins.filter(
      (p) => !isAndroid || !p.platforms || p.platforms.includes('android'),
    );
  }
}

export const pluginMarketplaceApi = new PluginRegistryApi();
