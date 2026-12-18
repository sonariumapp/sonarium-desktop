import { getVersion } from '@tauri-apps/api/app';
import { appLogDir } from '@tauri-apps/api/path';
import { save } from '@tauri-apps/plugin-dialog';
import { writeTextFile } from '@tauri-apps/plugin-fs';
import { revealItemInDir } from '@tauri-apps/plugin-opener';
import { useCallback, useRef } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';
import type { LogEntryData } from '@nuclearplayer/ui';

import { formatDiagnosticsForExport } from '../services/diagnostics';
import { Logger } from '../services/logger';
import { redactSensitiveText } from '../services/privacyRedaction';
import { shareTextContent } from '../services/shareService';

const formatLogForExport = (log: LogEntryData): string => {
  const timestamp = log.timestamp.toISOString();
  const level = log.level.toUpperCase().padEnd(5);
  const scope =
    log.source.type === 'plugin'
      ? `plugin:${log.source.scope}`
      : log.source.scope;
  const scopePart = scope ? ` [${redactSensitiveText(scope)}]` : '';
  const targetPart = log.target ? ` [${redactSensitiveText(log.target)}]` : '';
  return `[${timestamp}] [${level}]${targetPart}${scopePart} ${redactSensitiveText(log.message)}`;
};

export const generateExportContent = async (
  logs: LogEntryData[],
): Promise<string> => {
  const appVersion = await getVersion();

  const header = [
    '# Sonarium - Redacted Log Export',
    `# Version: ${appVersion}`,
    `# Platform: ${navigator.platform}`,
    `# Exported: ${new Date().toISOString()}`,
    `# Entries: ${logs.length}`,
    '# URLs, query strings, tokens and authorization headers are redacted.',
    ...formatDiagnosticsForExport(),
    '#',
    '',
  ].join('\n');

  const logLines = logs.map(formatLogForExport).join('\n');
  return header + logLines;
};

export const useLogExport = (
  logs: LogEntryData[],
  publicLogsEnabled = false,
) => {
  const { t } = useTranslation('logs');
  const logsRef = useRef(logs);
  logsRef.current = logs;

  const savePublicLogs = useCallback(
    async (silent = false): Promise<boolean> => {
      const android = window.NuclearAndroid;
      if (!android?.savePublicLog) {
        return false;
      }
      try {
        const content = await generateExportContent(logsRef.current);
        const result = android.savePublicLog('nuclear-logs.txt', content);
        if (result !== 'OK') {
          if (!silent) {
            toast.error(result.replace(/^ERROR:\s*/, ''));
          }
          return false;
        }
        if (!silent) {
          toast.success(t('publicLogsSaved'));
        }
        return true;
      } catch (error) {
        if (!silent) {
          toast.error(error instanceof Error ? error.message : String(error));
        }
        return false;
      }
    },
    [t],
  );

  const removePublicLogs = useCallback(async () => {
    try {
      const result = window.NuclearAndroid?.deletePublicLogs?.();
      if (result && result !== 'OK') {
        toast.error(result.replace(/^ERROR:\s*/, ''));
        return;
      }
      toast.success(t('publicLogsRemoved'));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  }, [t]);

  const exportLogs = useCallback(async () => {
    const filePath = await save({
      defaultPath: `nuclear-logs-${new Date().toISOString().slice(0, 10)}.txt`,
      filters: [{ name: 'Text Files', extensions: ['txt'] }],
    });

    if (!filePath) {
      return;
    }

    const content = await generateExportContent(logsRef.current);
    await writeTextFile(filePath, content);
    toast.success(t('exportSuccess'));
  }, [t]);

  const shareLogs = useCallback(async () => {
    const content = await generateExportContent(logsRef.current);
    await shareTextContent({
      title: t('shareTitle'),
      text: content,
      successLabel: t('shareSuccess'),
    });
  }, [t]);

  const openLogFolder = useCallback(async () => {
    const android = window.NuclearAndroid;
    if (android?.openPublicLogsFolder) {
      // Refresh the file so the folder always holds the newest entries, but
      // keep quiet: the user asked to open the folder, not to save it.
      if (publicLogsEnabled) {
        await savePublicLogs(true);
      }
      const result = android.openPublicLogsFolder();
      if (!result.startsWith('OK')) {
        const reason = result.replace(/^ERROR:\s*/, '');
        if (reason.includes('no nuclear-logs folder')) {
          toast.error(t('publicLogsEnableHint'));
        } else {
          toast.error(reason);
        }
      }
      return;
    }
    const logDir = await appLogDir();
    if (!logDir) {
      Logger.fs.error('appLogDir returned undefined');
      return;
    }
    await revealItemInDir(logDir);
  }, [publicLogsEnabled, savePublicLogs, t]);

  return {
    exportLogs,
    shareLogs,
    openLogFolder,
    savePublicLogs,
    removePublicLogs,
  };
};
