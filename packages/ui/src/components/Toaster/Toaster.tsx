import { FC, useEffect, useState } from 'react';
import { Toaster as SonnerToaster } from 'sonner';

type ToasterProps = {
  position?:
    | 'top-left'
    | 'top-right'
    | 'top-center'
    | 'bottom-left'
    | 'bottom-right'
    | 'bottom-center';
  richColors?: boolean;
  expand?: boolean;
  closeButton?: boolean;
};

const useIsPhone = () => {
  const [isPhone, setIsPhone] = useState(false);

  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) {
      return;
    }
    const query = window.matchMedia?.('(max-width: 767px)');
    if (!query) {
      return;
    }
    const update = () => setIsPhone(query.matches === true);
    update();
    query.addEventListener?.('change', update);
    return () => query.removeEventListener?.('change', update);
  }, []);

  return isPhone;
};

const ToasterImpl: FC<ToasterProps> = ({
  position = 'bottom-right',
  richColors = false,
  expand = false,
  closeButton = false,
}) => {
  const isPhone = useIsPhone();

  return (
    <SonnerToaster
      style={{ fontFamily: 'inherit', overflowWrap: 'anywhere' }}
      position={isPhone ? 'top-center' : position}
      offset={isPhone ? { top: 76 } : undefined}
      mobileOffset={isPhone ? { top: 76 } : { bottom: 64 }}
      richColors={richColors}
      expand={expand}
      closeButton={closeButton}
      toastOptions={{
        unstyled: true,
        classNames: {
          toast:
            'surface-popover border-border border-(length:--border-width) font-bold shadow-shadow rounded-md text-sm flex items-center gap-2 p-4 w-80 [&:has(button)]:justify-between select-none',
          description: 'font-normal',
          actionButton:
            'font-normal border-(length:--border-width) text-sm h-6 px-2 surface-primary border-border rounded-md shrink-0',
          cancelButton:
            'font-normal border-(length:--border-width) text-sm h-6 px-2 bg-muted text-muted-foreground border-border rounded-md shrink-0',
          loading:
            '[&[data-sonner-toast]_[data-icon]]:flex [&[data-sonner-toast]_[data-icon]]:size-4 [&[data-sonner-toast]_[data-icon]]:relative [&[data-sonner-toast]_[data-icon]]:justify-start [&[data-sonner-toast]_[data-icon]]:items-center [&[data-sonner-toast]_[data-icon]]:flex-shrink-0',
          success:
            '!surface-accent-green !border-(length:--border-width) !border-border',
          error:
            '!surface-accent-red !border-(length:--border-width) !border-border',
          warning:
            '!surface-accent-orange !border-(length:--border-width) !border-border',
          info: '!surface-accent-cyan !border-(length:--border-width) !border-border',
        },
      }}
    />
  );
};

export const Toaster = ToasterImpl;
