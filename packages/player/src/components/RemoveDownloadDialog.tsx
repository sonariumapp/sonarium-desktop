import { type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';

import { ConfirmActionDialog } from './ConfirmActionDialog';

type RemoveDownloadDialogProps = {
  isOpen: boolean;
  trackTitle?: string;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
};

export const RemoveDownloadDialog: FC<RemoveDownloadDialogProps> = ({
  isOpen,
  trackTitle,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation('common');

  return (
    <ConfirmActionDialog
      isOpen={isOpen}
      title={t('confirm.removeDownload.title')}
      description={t('confirm.removeDownload.description', {
        title: trackTitle ?? t('confirm.removeDownload.thisSong'),
      })}
      confirmLabel={t('confirm.removeDownload.action')}
      confirmTestId="confirm-remove-download"
      onClose={onClose}
      onConfirm={onConfirm}
    />
  );
};
