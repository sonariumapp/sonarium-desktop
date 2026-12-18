import { getSetting, useSettingsStore } from '../stores/settingsStore';
import { errorMessage } from '../utils/errorMessage';
import { Logger } from './logger';
import { commands } from './tauri/bindings';

export const HISTORY_RETENTION_SETTING_ID = 'core.history.retentionDays';
export const HISTORY_RETENTION_OPTIONS = [0, 30, 90, 180, 365] as const;

const MS_PER_DAY = 24 * 60 * 60 * 1000;

export const historyRetentionDays = (
  value: unknown = getSetting(HISTORY_RETENTION_SETTING_ID),
): number => {
  const parsed =
    typeof value === 'number'
      ? value
      : Number.parseInt(String(value ?? ''), 10);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    return 0;
  }
  return parsed;
};

export const applyHistoryRetention = async (): Promise<number> => {
  const days = historyRetentionDays();
  if (days <= 0) {
    return 0;
  }
  const cutoff = Date.now() - days * MS_PER_DAY;
  try {
    const pruned = await commands.historyPruneBefore(cutoff);
    if (pruned > 0) {
      Logger.history.info(
        `Pruned ${pruned} history ${pruned === 1 ? 'play' : 'plays'} older than ${days} days`,
      );
    }
    return pruned;
  } catch (error) {
    Logger.history.warn(
      `History retention prune failed: ${errorMessage(error)}`,
    );
    return 0;
  }
};

export const initHistoryRetention = () => {
  let lastDays = historyRetentionDays();
  void applyHistoryRetention();
  return useSettingsStore.subscribe(() => {
    const nextDays = historyRetentionDays();
    if (nextDays !== lastDays) {
      lastDays = nextDays;
      void applyHistoryRetention();
    }
  });
};
