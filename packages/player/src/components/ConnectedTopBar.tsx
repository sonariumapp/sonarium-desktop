import { useCanGoBack, useRouter } from '@tanstack/react-router';
import { ArrowLeft, ListMusic, Menu } from 'lucide-react';
import { FC } from 'react';

import {
  Button,
  Tooltip,
  TopBar,
  TopBarLogo,
  TopBarNavigation,
} from '@nuclearplayer/ui';

import { useAppVersion } from '../hooks/useAppVersion';
import { useCanGoForward } from '../hooks/useCanGoForward';
import { useCoreSetting } from '../hooks/useCoreSetting';
import { useFramelessWindow } from '../hooks/useFramelessWindow';
import { haptic } from '../services/androidMediaBridge';
import { useMobileEnhancementsStore } from '../services/mobileEnhancements';
import { useLayoutStore } from '../stores/layoutStore';
import { useQueueStore } from '../stores/queue/queueStore';
import { isAndroidPhoneRuntime } from '../utils/runtime';
import { ConnectDevicesButton } from './ConnectDevicesButton';
import { ConnectedThemeController } from './ConnectedThemeController';
import { JamQrCodeButton } from './JamQrCodeButton';
import { SearchBox } from './SearchBox';
import { UpdateBadge } from './UpdateBadge';

export const ConnectedTopBar: FC = () => {
  const router = useRouter();
  const { version } = useAppVersion();
  const canGoBack = useCanGoBack();
  const canGoForward = useCanGoForward();
  const frameless = useFramelessWindow();
  const [isTitleBarEnabled] = useCoreSetting<boolean>(
    'appearance.customTitleBar',
  );
  const { toggleLeftSidebar, toggleRightSidebar } = useLayoutStore();
  const queueCount = useQueueStore((state) => state.items.length);
  const setNowPlayingOpen = useMobileEnhancementsStore(
    (state) => state.setNowPlayingOpen,
  );
  const setNowPlayingTab = useMobileEnhancementsStore(
    (state) => state.setNowPlayingTab,
  );
  const isAndroid = isAndroidPhoneRuntime();
  const openQueue = () => {
    if (isAndroid) {
      setNowPlayingTab('queue');
      setNowPlayingOpen(true);
      return;
    }
    toggleRightSidebar();
  };

  const handleMobileBack = () => {
    const backFn = (window as unknown as { __NUCLEAR_BACK__?: () => boolean })
      .__NUCLEAR_BACK__;
    if (backFn && backFn()) {
      return;
    }
    router.history.back();
  };

  return (
    <TopBar draggable={frameless}>
      <div className="flex flex-row items-center gap-1.5 md:gap-4">
        <Button
          size="icon"
          variant="text"
          className={isAndroid ? 'size-11' : 'md:hidden'}
          onClick={() => {
            haptic('light');
            toggleLeftSidebar();
          }}
          aria-label="Menu"
        >
          <Menu size={16} />
        </Button>
        <Button
          size="icon"
          variant="text"
          className={isAndroid ? 'size-11' : 'md:hidden'}
          onClick={() => {
            haptic('light');
            handleMobileBack();
          }}
          aria-label="Back"
        >
          <ArrowLeft size={16} />
        </Button>
        {!isTitleBarEnabled && !isAndroid && (
          <div className="hidden md:flex">
            <Tooltip
              content={`Nuclear ${version}`}
              side="bottom"
              wrapperClassName="flex items-center"
            >
              <TopBarLogo />
            </Tooltip>
          </div>
        )}
        {!isAndroid && (
          <div className="hidden md:flex">
            <TopBarNavigation
              onBack={() => router.history.back()}
              onForward={() => router.history.forward()}
              canGoBack={canGoBack}
              canGoForward={canGoForward}
            />
          </div>
        )}
        {!isAndroid && (
          <div className="hidden md:flex">
            <UpdateBadge />
          </div>
        )}
      </div>
      <SearchBox />
      <div className="flex flex-row items-center justify-end gap-1.5 md:gap-2">
        {!isAndroid && (
          <div className="hidden md:flex">
            <JamQrCodeButton />
          </div>
        )}
        {!isAndroid && (
          <div className="hidden md:flex">
            <ConnectDevicesButton />
          </div>
        )}
        <ConnectedThemeController />
        <Button
          size="icon"
          variant="text"
          className={isAndroid ? 'relative size-11' : 'relative md:hidden'}
          onClick={() => {
            haptic('light');
            openQueue();
          }}
          aria-label="Queue"
        >
          <ListMusic size={16} />
          {queueCount > 0 && (
            <span className="bg-primary text-primary-foreground border-border absolute top-0.5 right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full border px-0.5 text-[9px] font-bold">
              {queueCount}
            </span>
          )}
        </Button>
      </div>
    </TopBar>
  );
};
