import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createRouter, RouterProvider } from '@tanstack/react-router';
import { platform } from '@tauri-apps/plugin-os';
import { MotionConfig } from 'motion/react';
import { FC, useEffect } from 'react';
import { I18nextProvider } from 'react-i18next';

import { i18n } from '@nuclearplayer/i18n';
import { Platform, PlatformProvider } from '@nuclearplayer/ui';

import { useHistoryRecoveryNotice } from './hooks/useHistoryRecoveryNotice';
import { usePowerSaveMode } from './hooks/usePowerSaveMode';
import { useYtdlpDownload } from './hooks/useYtdlpDownload';
import { routeTree } from './routeTree.gen';
import { mountNavigationRouter } from './services/navigationHost';

const router = createRouter({ routeTree });
const defaultQueryClient = new QueryClient();

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}

type AppProps = {
  routerProp?: typeof router;
  queryClientProp?: QueryClient;
};

const App: FC<AppProps> = ({ routerProp, queryClientProp }) => {
  useYtdlpDownload();
  useHistoryRecoveryNotice();
  const powerSave = usePowerSaveMode();
  const activeRouter = routerProp ?? router;
  useEffect(() => {
    mountNavigationRouter(activeRouter);
  }, [activeRouter]);

  return (
    <MotionConfig reducedMotion={powerSave ? 'always' : 'user'}>
      <PlatformProvider platform={platform() as Platform}>
        <I18nextProvider i18n={i18n}>
          <QueryClientProvider client={queryClientProp ?? defaultQueryClient}>
            <RouterProvider router={activeRouter} />
          </QueryClientProvider>
        </I18nextProvider>
      </PlatformProvider>
    </MotionConfig>
  );
};

export default App;
