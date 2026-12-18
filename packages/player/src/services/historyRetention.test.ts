import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { setSetting, useSettingsStore } from '../stores/settingsStore';
import {
  applyHistoryRetention,
  HISTORY_RETENTION_SETTING_ID,
  historyRetentionDays,
  initHistoryRetention,
} from './historyRetention';

const pruneMock = vi.hoisted(() => vi.fn());

vi.mock('./tauri/bindings', () => ({
  commands: { historyPruneBefore: pruneMock },
}));

const DAY_MS = 24 * 60 * 60 * 1000;

describe('history retention', () => {
  beforeEach(() => {
    pruneMock.mockReset();
    pruneMock.mockResolvedValue(0);
    useSettingsStore.setState({ values: {}, definitions: {} });
    vi.spyOn(Date, 'now').mockReturnValue(10 * DAY_MS + 123);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('parses retention values and treats missing or zero as keep forever', () => {
    expect(historyRetentionDays(undefined)).toBe(0);
    expect(historyRetentionDays('0')).toBe(0);
    expect(historyRetentionDays('30')).toBe(30);
    expect(historyRetentionDays(90)).toBe(90);
    expect(historyRetentionDays('nonsense')).toBe(0);
  });

  it('prunes plays older than the configured number of days', async () => {
    await setSetting(HISTORY_RETENTION_SETTING_ID, '30');
    pruneMock.mockResolvedValue(4);

    await expect(applyHistoryRetention()).resolves.toBe(4);

    expect(pruneMock).toHaveBeenCalledWith(Date.now() - 30 * DAY_MS);
  });

  it('does not call the prune command when retention is keep forever', async () => {
    await setSetting(HISTORY_RETENTION_SETTING_ID, '0');

    await expect(applyHistoryRetention()).resolves.toBe(0);
    expect(pruneMock).not.toHaveBeenCalled();
  });

  it('reapplies retention when the setting changes', async () => {
    await setSetting(HISTORY_RETENTION_SETTING_ID, '30');
    const unsubscribe = initHistoryRetention();
    try {
      await vi.waitFor(() => expect(pruneMock).toHaveBeenCalledTimes(1));

      await setSetting(HISTORY_RETENTION_SETTING_ID, '90');
      await vi.waitFor(() => expect(pruneMock).toHaveBeenCalledTimes(2));
      expect(pruneMock).toHaveBeenLastCalledWith(Date.now() - 90 * DAY_MS);
    } finally {
      unsubscribe();
    }
  });

  it('swallows prune failures without breaking settings changes', async () => {
    await setSetting(HISTORY_RETENTION_SETTING_ID, '30');
    pruneMock.mockRejectedValue(new Error('database busy'));

    await expect(applyHistoryRetention()).resolves.toBe(0);
  });
});
