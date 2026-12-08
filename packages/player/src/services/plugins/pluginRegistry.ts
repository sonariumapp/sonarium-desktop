import { LazyStore } from '@tauri-apps/plugin-store';

import type { PluginIcon } from '@nuclearplayer/plugin-sdk';

import { Logger } from '../logger';

const REGISTRY_FILE = 'plugins.json';
const PREFIX = 'plugins.';
const store = new LazyStore(REGISTRY_FILE);

export type PluginInstallationMethod = 'dev' | 'store';

export type PluginRegistryEntry = {
  id: string;
  version: string;
  path: string;
  installationMethod: PluginInstallationMethod;
  originalPath?: string;
  icon?: PluginIcon;
  enabled: boolean;
  installedAt: string;
  lastUpdatedAt: string;
  lastUpdatedSha256?: string;
  warnings?: string[];
};

const keyFor = (id: string): string => `${PREFIX}${id}`;

export const listRegistryEntries = async (): Promise<PluginRegistryEntry[]> => {
  const entries = await store.entries();
  const res: PluginRegistryEntry[] = [];
  Array.from(entries).forEach(([key, value]) => {
    if (String(key).startsWith(PREFIX)) {
      res.push(value as PluginRegistryEntry);
    }
  });
  return res;
};

export const getRegistryEntry = async (
  id: string,
): Promise<PluginRegistryEntry | undefined> => {
  const value = await store.get<PluginRegistryEntry | undefined>(keyFor(id));
  if (value) {
    return value;
  }
  return undefined;
};

export const upsertRegistryEntry = async (
  entry: PluginRegistryEntry,
): Promise<void> => {
  Logger.plugins.debug(
    `Upserting registry entry for ${entry.id}@${entry.version}`,
  );
  await store.set(keyFor(entry.id), entry);
  await store.save();
};

export const setRegistryEntryEnabled = async (
  id: string,
  enabled: boolean,
): Promise<void> => {
  const current = await getRegistryEntry(id);
  if (!current) {
    Logger.plugins.warn(
      `Cannot set enabled=${enabled} for ${id}: not found in registry`,
    );
    return;
  }
  const next: PluginRegistryEntry = { ...current, enabled };
  await store.set(keyFor(id), next);
  await store.save();
  Logger.plugins.debug(`Set registry entry ${id} enabled=${enabled}`);
};

export const setRegistryEntryWarnings = async (
  id: string,
  warnings: string[],
): Promise<void> => {
  const current = await getRegistryEntry(id);
  if (!current) {
    return;
  }
  const next: PluginRegistryEntry = {
    ...current,
    warnings: warnings.length ? warnings : undefined,
  };
  await store.set(keyFor(id), next);
  await store.save();
};

export const setRegistryEntryIcon = async (
  id: string,
  icon: PluginIcon,
): Promise<void> => {
  const current = await getRegistryEntry(id);
  if (!current) {
    return;
  }
  const next: PluginRegistryEntry = { ...current, icon };
  await store.set(keyFor(id), next);
  await store.save();
  Logger.plugins.debug(`Set registry entry ${id} icon`);
};

export const setRegistryEntryLastUpdatedSha256 = async (
  id: string,
  sha256: string,
): Promise<void> => {
  const current = await getRegistryEntry(id);
  if (!current) {
    return;
  }
  const next: PluginRegistryEntry = {
    ...current,
    lastUpdatedSha256: sha256,
    lastUpdatedAt: new Date().toISOString(),
  };
  await store.set(keyFor(id), next);
  await store.save();
};

export const removeRegistryEntry = async (id: string): Promise<void> => {
  Logger.plugins.debug(`Removing registry entry for ${id}`);
  await store.delete(keyFor(id));
  await store.save();
};
