import { useEffect } from 'react';
import { toast } from 'sonner';

import { i18n } from '@nuclearplayer/i18n';

import { Logger } from '../services/logger';
import { commands } from '../services/tauri/bindings';
import { errorMessage } from '../utils/errorMessage';

let pendingNotice: Promise<string | null> | null = null;

const requestRecoveryNotice = async (): Promise<string | null> => {
  try {
    return await commands.historyTakeRecoveryNotice();
  } catch (error) {
    Logger.history.warn(
      `Failed to read history recovery notice: ${errorMessage(error)}`,
    );
    return null;
  }
};

const takeRecoveryNotice = () => {
  pendingNotice ??= requestRecoveryNotice();
  return pendingNotice;
};

export const useHistoryRecoveryNotice = () => {
  useEffect(() => {
    let active = true;
    void takeRecoveryNotice().then((path) => {
      if (!active || !path) {
        return;
      }
      if (typeof toast.warning !== 'function') {
        return;
      }
      toast.warning(i18n.t('history:recovery.title'), {
        id: 'history-recovery-notice',
        description: i18n.t('history:recovery.description', { path }),
      });
    });
    return () => {
      active = false;
    };
  }, []);
};
