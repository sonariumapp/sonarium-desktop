import { useEffect, useRef, useState, type FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, Dialog } from '@nuclearplayer/ui';

type ConfirmActionDialogProps = {
  isOpen: boolean;
  title: string;
  description: string;
  confirmLabel: string;
  confirmTestId?: string;
  onClose: () => void;
  onConfirm: () => void | Promise<void>;
};

export const ConfirmActionDialog: FC<ConfirmActionDialogProps> = ({
  isOpen,
  title,
  description,
  confirmLabel,
  confirmTestId,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation('common');
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);

  useEffect(() => {
    if (!isOpen) {
      pendingRef.current = false;
      setPending(false);
    }
  }, [isOpen]);

  const handleConfirm = async () => {
    // A double tap on the confirm button must not run the destructive action
    // twice while the first call is still persisting.
    if (pendingRef.current) {
      return;
    }
    pendingRef.current = true;
    setPending(true);
    try {
      await onConfirm();
    } finally {
      pendingRef.current = false;
      setPending(false);
    }
  };

  return (
    <Dialog.Root isOpen={isOpen} onClose={onClose}>
      <Dialog.Title>{title}</Dialog.Title>
      <Dialog.Description>{description}</Dialog.Description>
      <Dialog.Actions>
        <Dialog.Close>{t('actions.cancel')}</Dialog.Close>
        <Button
          intent="danger"
          disabled={pending}
          data-testid={confirmTestId}
          onClick={() => void handleConfirm()}
        >
          {confirmLabel}
        </Button>
      </Dialog.Actions>
    </Dialog.Root>
  );
};
