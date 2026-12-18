import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button } from '@nuclearplayer/ui';

import {
  clearDisposableCaches,
  getStorageBreakdown,
  type StorageBreakdown,
} from '../../services/storage';

const formatBytes = (bytes: number): string => {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B';
  }
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const rounded =
    value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1);
  return `${rounded} ${units[unit]}`;
};

export const StoragePanel = () => {
  const { t } = useTranslation('preferences');
  const [breakdown, setBreakdown] = useState<StorageBreakdown | null>(null);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [clearing, setClearing] = useState(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    setFailed(false);
    try {
      setBreakdown(await getStorageBreakdown());
    } catch {
      setFailed(true);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const clearCache = async () => {
    if (clearing) {
      return;
    }
    setClearing(true);
    try {
      await clearDisposableCaches();
      toast.success(t('storage.cleared'), {
        description: t('storage.clearedDetail'),
      });
      await refresh();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setClearing(false);
    }
  };

  const rows = breakdown
    ? [
        {
          key: 'downloads',
          label: t('storage.downloads'),
          value: formatBytes(breakdown.downloadBytes),
        },
        {
          key: 'localFiles',
          label: t('storage.localFiles'),
          value:
            breakdown.localFilesBytes === null
              ? t('storage.localFilesUnavailable')
              : formatBytes(breakdown.localFilesBytes),
        },
        {
          key: 'history',
          label: t('storage.history'),
          value: formatBytes(breakdown.historyBytes),
        },
        {
          key: 'plugins',
          label: t('storage.plugins'),
          value: formatBytes(breakdown.pluginsBytes),
        },
      ]
    : [];

  return (
    <div
      className="border-border bg-muted/40 mt-6 rounded-lg border px-4 py-4 text-sm"
      data-testid="storage-panel"
    >
      <div className="mb-1 font-bold">{t('storage.title')}</div>
      <p className="text-foreground/60 mb-4 text-xs">
        {t('storage.description')}
      </p>

      {loading && !breakdown ? (
        <p className="text-foreground/60 text-xs">{t('storage.loading')}</p>
      ) : failed ? (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <p className="text-destructive text-xs">{t('storage.error')}</p>
          <Button variant="secondary" size="sm" onClick={() => void refresh()}>
            {t('storage.retry')}
          </Button>
        </div>
      ) : breakdown ? (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="font-semibold">{t('storage.cache')}</div>
              <div className="text-foreground/60 text-xs">
                {t('storage.cacheHint')}
              </div>
            </div>
            <div className="flex items-center gap-3">
              <span className="font-mono text-xs">
                {formatBytes(breakdown.cacheBytes)}
              </span>
              <Button
                variant="secondary"
                size="sm"
                disabled={clearing}
                onClick={() => void clearCache()}
              >
                {clearing ? t('storage.clearing') : t('storage.clearCache')}
              </Button>
            </div>
          </div>

          <hr className="border-border my-4" />

          <div className="font-semibold">{t('storage.userFilesTitle')}</div>
          <p className="text-foreground/60 mt-1 text-xs">
            {t('storage.userFilesHint')}
          </p>
          <ul className="mt-3 flex flex-col gap-1.5">
            {rows.map((row) => (
              <li
                key={row.key}
                className="flex items-center justify-between gap-2 text-xs"
              >
                <span className="font-medium">{row.label}</span>
                <span className="text-foreground/60 font-mono">
                  {row.value}
                </span>
              </li>
            ))}
          </ul>
        </>
      ) : null}
    </div>
  );
};
