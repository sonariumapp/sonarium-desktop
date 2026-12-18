import { type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';

import { ConfirmActionDialog } from '../../../components/ConfirmActionDialog';

type DeletePlaylistDialogProps = {
  isOpen: boolean;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
};

export const DeletePlaylistDialog: FC<DeletePlaylistDialogProps> = ({
  isOpen,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation('playlists');

  return (
    <ConfirmActionDialog
      isOpen={isOpen}
      title={t('delete')}
      description={t('deleteConfirm')}
      confirmLabel={t('common:actions.delete')}
      confirmTestId="confirm-delete-playlist"
      onClose={onClose}
      onConfirm={onConfirm}
    />
  );
};
