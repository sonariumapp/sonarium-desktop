import { TriangleAlert } from 'lucide-react';
import { FC } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, EmptyState } from '@nuclearplayer/ui';

type ErrorStateProps = {
  message: string;
  onRetry?: () => void;
  className?: string;
  size?: 'sm' | 'default' | 'lg';
  'data-testid'?: string;
};

export const ErrorState: FC<ErrorStateProps> = ({
  message,
  onRetry,
  className,
  size = 'default',
  'data-testid': dataTestId,
}) => {
  const { t } = useTranslation('common');

  return (
    <EmptyState
      data-testid={dataTestId ?? 'error-state'}
      icon={<TriangleAlert size={size === 'sm' ? 24 : 40} />}
      title={message}
      size={size}
      className={className}
      action={
        onRetry ? (
          <Button
            onClick={() => {
              onRetry();
            }}
          >
            {t('actions.retry')}
          </Button>
        ) : undefined
      }
    />
  );
};
