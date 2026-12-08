import { FC, ReactNode } from 'react';

import { cn } from '../../utils';
import { Button } from '../Button';

type SettingsPanelNavigationItemProps = {
  id: string;
  label: string;
  icon?: ReactNode;
  isActive: boolean;
  onClick: () => void;
  layout?: 'pill' | 'tile';
  ariaCurrent?: 'page' | 'true';
};

export const SettingsPanelNavigationItem: FC<
  SettingsPanelNavigationItemProps
> = ({ id, label, icon, isActive, onClick, layout = 'pill', ariaCurrent }) => {
  const isTile = layout === 'tile';

  return (
    <Button
      data-testid={`settings-navigation-item-${id}`}
      aria-current={ariaCurrent}
      onClick={onClick}
      variant={isActive && !isTile ? 'default' : 'text'}
      size="default"
      className={cn(
        'h-11 shrink-0 gap-2 text-sm md:h-10 md:w-full md:justify-start md:px-4 md:py-2',
        isTile
          ? 'min-h-[50px] w-full flex-col justify-center gap-1 px-1 py-1.5 text-center text-[10px] leading-tight font-semibold whitespace-normal md:min-h-0 md:flex-row md:gap-2 md:px-4 md:py-2 md:text-sm md:font-normal md:whitespace-nowrap'
          : [
              'w-auto justify-center px-3 py-2 whitespace-nowrap md:w-full',
              isActive ? 'max-md:font-bold' : 'max-md:text-muted-foreground',
            ],
      )}
    >
      {icon && (
        <span
          className={cn(
            'flex shrink-0 items-center justify-center [&>svg]:size-4',
            isTile &&
              cn(
                'border-border size-8 rounded-md border-(length:--border-width) md:size-7',
                isActive ? 'surface-primary' : 'text-muted-foreground',
              ),
          )}
        >
          {icon}
        </span>
      )}
      <span
        className={cn(
          isTile && 'min-w-0',
          isTile && isActive && 'text-foreground font-bold',
          isTile && !isActive && 'text-muted-foreground',
        )}
      >
        {label}
      </span>
    </Button>
  );
};
