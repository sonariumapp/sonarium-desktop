import { FC, ReactNode } from 'react';

import { DialogRoot } from '../Dialog/DialogRoot';
import { SettingsPanelContent } from './SettingsPanelContent';
import { SettingsPanelNavigation } from './SettingsPanelNavigation';

export type SettingsNavigationItem = {
  id: string;
  label: string;
  icon?: ReactNode;
};

export type SettingsNavigationSection = {
  id: string;
  label: string;
  items: SettingsNavigationItem[];
  activeItemId: string | null;
  onSelect: (itemId: string) => void;
};

type SettingsPanelProps = {
  isOpen: boolean;
  onClose: () => void;
  sections: SettingsNavigationSection[];
  navigationFooter?: ReactNode;
  children: ReactNode;
};

const headerLabel = (sections: SettingsNavigationSection[]): string =>
  sections.find((section) => section.id === 'general')?.label ??
  sections[0]?.label ??
  '';

export const SettingsPanel: FC<SettingsPanelProps> = ({
  isOpen,
  onClose,
  sections,
  navigationFooter,
  children,
}) => (
  <DialogRoot
    isOpen={isOpen}
    onClose={onClose}
    className="narrow:inset-0 narrow:rounded-none narrow:border-0 fixed inset-8 flex w-auto max-w-none flex-col p-0 md:inset-auto md:top-1/2 md:left-1/2 md:h-[min(84vh,760px)] md:w-[min(92vw,1040px)] md:-translate-x-1/2 md:-translate-y-1/2 md:flex-row md:rounded-md md:border-(length:--border-width) [html[data-android='true']_&]:top-[max(1.75rem,env(safe-area-inset-top))] [html[data-android='true']_&]:bottom-[max(3.25rem,env(safe-area-inset-bottom))]"
  >
    <div
      data-testid="settings-panel-header"
      className="border-border flex h-14 shrink-0 items-center border-b-(length:--border-width) px-4 pr-16 md:hidden"
    >
      <span className="font-heading text-foreground truncate text-base font-extrabold tracking-tight uppercase">
        {headerLabel(sections)}
      </span>
    </div>
    <SettingsPanelNavigation sections={sections} footer={navigationFooter} />
    <SettingsPanelContent>{children}</SettingsPanelContent>
  </DialogRoot>
);
