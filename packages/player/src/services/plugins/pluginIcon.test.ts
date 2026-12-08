import type { PluginMetadata } from '@nuclearplayer/plugin-sdk';

import { pluginIconsEqual, withRegistryIcon } from './pluginIcon';

const metadata: PluginMetadata = {
  id: 'nuclear-plugin-test',
  name: 'nuclear-plugin-test',
  displayName: 'Test Plugin',
  version: '1.0.0',
  description: 'Test plugin',
  author: 'tester',
  categories: [],
  icon: { type: 'link', link: 'https://example.com/manifest.png' },
  permissions: [],
};

describe('plugin icon resolution', () => {
  it('prefers the registry icon over the manifest icon', () => {
    const resolved = withRegistryIcon(metadata, {
      type: 'link',
      link: 'https://example.com/registry.png',
    });

    expect(resolved.icon?.link).toBe('https://example.com/registry.png');
    expect(metadata.icon?.link).toBe('https://example.com/manifest.png');
  });

  it('falls back to the manifest icon without registry metadata', () => {
    expect(withRegistryIcon(metadata, undefined)).toBe(metadata);
  });

  it('compares icons by type and link', () => {
    expect(
      pluginIconsEqual(
        { type: 'link', link: 'https://example.com/icon.png' },
        { type: 'link', link: 'https://example.com/icon.png' },
      ),
    ).toBe(true);
    expect(
      pluginIconsEqual(
        { type: 'link', link: 'https://example.com/icon.png' },
        undefined,
      ),
    ).toBe(false);
  });
});
