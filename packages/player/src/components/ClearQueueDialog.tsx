import { type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';

import { ConfirmActionDialog } from './ConfirmActionDialog';

type ClearQueueDialogProps = {
  isOpen: boolean;
  itemCount: number;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
};

export const ClearQueueDialog: FC<ClearQueueDialogProps> = ({
  isOpen,
  itemCount,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation('common');

  return (
    <ConfirmActionDialog
      isOpen={isOpen}
      title={t('confirm.clearQueue.title')}
      description={t('confirm.clearQueue.description', {
        count: itemCount,
      })}
      confirmLabel={t('confirm.clearQueue.action')}
      confirmTestId="confirm-clear-queue"
      onClose={onClose}
      onConfirm={onConfirm}
    />
  );
};
