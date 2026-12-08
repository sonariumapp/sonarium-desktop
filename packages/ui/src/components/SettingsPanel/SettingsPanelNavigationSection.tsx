import { FC } from 'react';

import { cn } from '../../utils';
import { SettingsNavigationSection } from './SettingsPanel';
import { SettingsPanelNavigationItem } from './SettingsPanelNavigationItem';

type SettingsPanelNavigationSectionProps = {
  section: SettingsNavigationSection;
};

export const SettingsPanelNavigationSection: FC<
  SettingsPanelNavigationSectionProps
> = ({ section }) => {
  const isAppSection = section.id === 'app';

  return (
    <div
      data-testid={`settings-navigation-section-${section.id}`}
      className="flex flex-col gap-1 md:gap-1"
    >
      <div
        className={cn(
          'font-heading text-foreground px-1 pt-1 text-xs font-extrabold tracking-tight uppercase md:px-2 md:pt-3 md:pb-1 md:text-sm',
          section.id === 'general' && 'max-md:hidden',
        )}
      >
        {section.label}
      </div>
      <div
        className={cn(
          'pb-1 md:flex md:flex-col md:flex-wrap md:gap-1 md:overflow-visible md:pb-0',
          isAppSection
            ? 'grid grid-cols-5 gap-1'
            : 'flex gap-2 overflow-x-auto max-md:pr-1',
        )}
        style={{ scrollbarWidth: 'none' }}
      >
        {section.items.map((item) => (
          <SettingsPanelNavigationItem
            key={item.id}
            id={item.id}
            label={item.label}
            icon={item.icon}
            isActive={section.activeItemId === item.id}
            onClick={() => section.onSelect(item.id)}
            layout={isAppSection ? 'tile' : 'pill'}
            ariaCurrent={
              section.activeItemId === item.id
                ? isAppSection
                  ? 'page'
                  : 'true'
                : undefined
            }
          />
        ))}
      </div>
    </div>
  );
};
