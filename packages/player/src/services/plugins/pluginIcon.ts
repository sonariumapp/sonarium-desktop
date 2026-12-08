import type { PluginIcon, PluginMetadata } from '@nuclearplayer/plugin-sdk';

export const pluginIconsEqual = (
  a: PluginIcon | undefined,
  b: PluginIcon | undefined,
): boolean => a?.type === b?.type && a?.link === b?.link;

// Registry metadata is the curated source; the manifest icon is only a
// fallback for dev plugins and installs that predate registry icons.
export const withRegistryIcon = (
  metadata: PluginMetadata,
  registryIcon: PluginIcon | undefined,
): PluginMetadata =>
  registryIcon ? { ...metadata, icon: registryIcon } : metadata;
