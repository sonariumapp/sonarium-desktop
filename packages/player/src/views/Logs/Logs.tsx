import { useEffect, useState } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, LogViewer, ViewShell } from '@nuclearplayer/ui';

import { useLogExport } from '../../hooks/useLogExport';
import { useLogStream } from '../../hooks/useLogStream';
import { LocalDiagnosticsPanel } from './LocalDiagnosticsPanel';

const PUBLIC_LOGS_KEY = 'nuclear.logs.publicFolder';

const readPublicLogsFlag = (): boolean => {
  try {
    return localStorage.getItem(PUBLIC_LOGS_KEY) === '1';
  } catch {
    return false;
  }
};

export const Logs = () => {
  const { t } = useTranslation('logs');
  const { logs, scopes, targets, clearLogs } = useLogStream();
  void targets;
  const [publicLogs, setPublicLogs] = useState(readPublicLogsFlag);
  const {
    exportLogs,
    shareLogs,
    openLogFolder,
    savePublicLogs,
    removePublicLogs,
  } = useLogExport(logs, publicLogs);

  useEffect(() => {
    if (!publicLogs) {
      return;
    }
    // The log stream can be busy; only write after a quiet moment.
    const timer = window.setTimeout(() => {
      void savePublicLogs(true);
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [logs, publicLogs, savePublicLogs]);

  const setPublicLogsEnabled = (enabled: boolean) => {
    setPublicLogs(enabled);
    try {
      if (enabled) {
        localStorage.setItem(PUBLIC_LOGS_KEY, '1');
      } else {
        localStorage.removeItem(PUBLIC_LOGS_KEY);
      }
    } catch {
      // Storage unavailable; the toggle still works for this session.
    }
    if (enabled) {
      void savePublicLogs();
    } else {
      void removePublicLogs();
    }
  };

  return (
    <ViewShell title={t('title')}>
      <div className="border-border bg-muted/40 mb-4 rounded-xl border-(length:--border-width) p-3 text-xs">
        <label className="flex min-h-[44px] cursor-pointer items-center gap-3 font-bold">
          <input
            type="checkbox"
            checked={publicLogs}
            onChange={(event) => setPublicLogsEnabled(event.target.checked)}
          />
          {t('publicLogsLabel')}
        </label>
        <p className="mt-1 opacity-70">{t('publicLogsDescription')}</p>
        <div className="mt-2 flex gap-2">
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void savePublicLogs()}
          >
            {t('saveNowButton')}
          </Button>
        </div>
      </div>
      <LocalDiagnosticsPanel onShare={shareLogs} />
      <LogViewer
        logs={logs}
        scopes={scopes}
        onClear={clearLogs}
        onExport={exportLogs}
        onOpenLogFolder={openLogFolder}
      />
    </ViewShell>
  );
};
