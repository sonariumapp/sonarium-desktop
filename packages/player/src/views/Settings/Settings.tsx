import { Fragment, useState } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, ScrollableArea, ViewShell } from '@nuclearplayer/ui';

import { ConfirmActionDialog } from '../../components/ConfirmActionDialog';
import { useDownloadStore } from '../../stores/downloadStore';
import { BackendApiPanel } from './BackendApiPanel';
import { SettingsSection } from './SettingsSection';
import { StoragePanel } from './StoragePanel';
import { useSettingsGroups } from './useSettingsGroups';
import { useSettingsScrollSpy } from './useSettingsScrollSpy';

export const Settings = () => {
  const { t } = useTranslation('preferences');
  const { t: tCommon } = useTranslation('common');
  const groups = useSettingsGroups();
  const { viewportRef, registerSection } = useSettingsScrollSpy();
  const downloadedCount = useDownloadStore((s) => Object.keys(s.items).length);
  const clearAllDownloads = useDownloadStore((s) => s.clearAllDownloads);
  const [clearDownloadsOpen, setClearDownloadsOpen] = useState(false);

  return (
    <ViewShell title={t('general.title')} hideTitleOnMobile>
      <div className="flex w-full min-w-0 flex-1 flex-col items-center overflow-hidden">
        <ScrollableArea
          className="w-full max-w-[696px] flex-1 overflow-hidden md:min-w-[300px]"
          viewportRef={viewportRef}
        >
          <div className="px-2 pb-10 [overflow-wrap:anywhere] break-words">
            {groups.map((group, index) => (
              <Fragment key={group.name}>
                {index > 0 && <hr className="border-foreground/10 my-6" />}
                <div
                  ref={registerSection(group.name)}
                  data-testid={`settings-section-${group.name}`}
                >
                  <SettingsSection
                    title={t(`${group.name}.title`, group.name)}
                    settings={group.settings}
                  />
                  {group.name === 'playback' && downloadedCount > 0 && (
                    <div className="border-border bg-muted/40 mt-6 flex flex-wrap items-center justify-between gap-3 rounded-lg border px-4 py-3 text-sm">
                      <span>
                        Offline cache: {downloadedCount} downloaded song
                        {downloadedCount === 1 ? '' : 's'}
                      </span>
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => setClearDownloadsOpen(true)}
                      >
                        Clear offline downloads
                      </Button>
                    </div>
                  )}
                  {group.name === 'integrations' && <BackendApiPanel />}
                </div>
              </Fragment>
            ))}
            <StoragePanel />
          </div>
        </ScrollableArea>
      </div>
      <ConfirmActionDialog
        isOpen={clearDownloadsOpen}
        title={tCommon('confirm.clearDownloads.title')}
        description={tCommon('confirm.clearDownloads.description')}
        confirmLabel={tCommon('confirm.clearDownloads.action')}
        confirmTestId="confirm-clear-downloads-settings"
        onClose={() => setClearDownloadsOpen(false)}
        onConfirm={async () => {
          setClearDownloadsOpen(false);
          await clearAllDownloads();
        }}
      />
    </ViewShell>
  );
};
