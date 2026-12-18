import { type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';

import { ConfirmActionDialog } from '../../../components/ConfirmActionDialog';

type DeleteFolderDialogProps = {
  isOpen: boolean;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
};

export const DeleteFolderDialog: FC<DeleteFolderDialogProps> = ({
  isOpen,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation('playlists');

  return (
    <ConfirmActionDialog
      isOpen={isOpen}
      title={t('folders.delete')}
      description={t('folders.deleteConfirm')}
      confirmLabel={t('common:actions.delete')}
      confirmTestId="confirm-delete-folder"
      onClose={onClose}
      onConfirm={onConfirm}
    />
  );
};
