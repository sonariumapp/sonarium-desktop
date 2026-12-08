import {
  createRootRoute,
  ErrorComponentProps,
  useRouter,
} from '@tanstack/react-router';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  CableIcon,
  DiscIcon,
  GaugeIcon,
  HistoryIcon,
  ListMusicIcon,
  MicVocalIcon,
  MusicIcon,
  SettingsIcon,
  SlidersHorizontalIcon,
  SparklesIcon,
  UserIcon,
} from 'lucide-react';
import { useEffect } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import {
  Button,
  PlayerShell,
  PlayerWorkspace,
  RouteTransition,
  SidebarNavigation,
  SidebarNavigationItem,
  Toaster,
} from '@nuclearplayer/ui';

import { ConnectedPlayerBar } from '../components/ConnectedPlayerBar';
import {
  ConnectedQueuePanel,
  QueueHeaderActions,
} from '../components/ConnectedQueuePanel';
import { ConnectedSettingsModal } from '../components/ConnectedSettingsModal';
import { ConnectedStreamVerification } from '../components/ConnectedStreamVerification';
import { ConnectedTitleBar } from '../components/ConnectedTitleBar';
import { ConnectedTopBar } from '../components/ConnectedTopBar';
import { CustomViewSidebarEntries } from '../components/CustomViewSidebarEntries';
import { DesktopEnhancementsShell } from '../components/DesktopEnhancementsShell';
import { DevTools } from '../components/DevTools';
import { FlatpakWarningBanner } from '../components/FlatpakWarningBanner';
import { KeypadNavigation } from '../components/KeypadNavigation';
import { MobileAndroidShell } from '../components/MobileAndroidShell';
import { SoundProvider } from '../components/SoundProvider';
import { SplashIntro } from '../components/SplashIntro';
import { StreamResolver } from '../components/StreamResolver';
import { useMobileEnhancementsStore } from '../services/mobileEnhancements';
import { GlobalShortcuts } from '../shortcuts';
import { useLayoutStore } from '../stores/layoutStore';
import { useSettingsModalStore } from '../stores/settingsModalStore';
import { useStartupStore } from '../stores/startupStore';
import { isAndroidTvRuntime } from '../utils/runtime';

const RootComponent = () => {
  const { t } = useTranslation('navigation');
  const { t: tPrefs } = useTranslation('preferences');
  const {
    leftSidebar,
    rightSidebar,
    toggleLeftSidebar,
    toggleRightSidebar,
    setLeftSidebarWidth,
    setRightSidebarWidth,
  } = useLayoutStore();
  const router = useRouter();
  const openSettings = useSettingsModalStore((state) => state.open);
  const openDesktopHub = useMobileEnhancementsStore((s) => s.openDesktopHub);
  useStartupStore((state) => state.isStartingUp);
  useEffect(() => {
    if (
      typeof navigator !== 'undefined' &&
      /Android/i.test(navigator.userAgent)
    ) {
      document.documentElement.setAttribute('data-android', 'true');
    }
    if (isAndroidTvRuntime()) {
      document.documentElement.setAttribute('data-android-tv', 'true');
    }
    try {
      const win = getCurrentWindow();
      win
        .show()
        .then(() => win.setFocus())
        .catch(() => {});
    } catch {
      // Ignore on mobile WebView
    }
  }, []);

  const isMobileEnv = () =>
    typeof window !== 'undefined' &&
    !isAndroidTvRuntime() &&
    (window.innerWidth < 768 ||
      (typeof navigator !== 'undefined' &&
        /Android/i.test(navigator.userAgent)));

  useEffect(() => {
    const handleBack = (): boolean => {
      const mobileState = useMobileEnhancementsStore.getState();
      // Topmost overlays first: the multi-source stream switcher sits above
      // everything (z-60), then the full-screen sheets (z-50).
      if (mobileState.desktopStreamPickerOpen) {
        mobileState.setDesktopStreamPickerOpen(false);
        return true;
      }
      if (mobileState.desktopHubOpen) {
        mobileState.setDesktopHubOpen(false);
        return true;
      }
      if (mobileState.mobileStreamPickerOpen) {
        mobileState.setMobileStreamPickerOpen(false);
        return true;
      }
      if (mobileState.offlineDrawerOpen) {
        mobileState.setOfflineDrawerOpen(false);
        return true;
      }
      if (mobileState.nowPlayingOpen) {
        mobileState.setNowPlayingOpen(false);
        return true;
      }
      const settingsState = useSettingsModalStore.getState();
      if (settingsState.isOpen) {
        settingsState.close();
        return true;
      }
      const layout = useLayoutStore.getState();
      const isMobile = isMobileEnv();
      if (isMobile && !layout.leftSidebar.isCollapsed) {
        layout.toggleLeftSidebar();
        return true;
      }
      if (isMobile && !layout.rightSidebar.isCollapsed) {
        layout.toggleRightSidebar();
        return true;
      }
      if (router.history.canGoBack()) {
        router.history.back();
        return true;
      }
      if (window.location.pathname !== '/playlists') {
        void router.navigate({ to: '/playlists' });
        return true;
      }
      return false;
    };
    (
      window as unknown as { __NUCLEAR_BACK__?: () => boolean }
    ).__NUCLEAR_BACK__ = handleBack;
    return () => {
      delete (window as unknown as { __NUCLEAR_BACK__?: () => boolean })
        .__NUCLEAR_BACK__;
    };
  }, [router]);

  const handleNavClick = () => {
    if (isMobileEnv() && !leftSidebar.isCollapsed) {
      toggleLeftSidebar();
    }
  };
  const closeMobileDrawers = () => {
    if (!leftSidebar.isCollapsed) {
      toggleLeftSidebar();
    }
    if (!rightSidebar.isCollapsed) {
      toggleRightSidebar();
    }
  };
  return (
    <PlayerShell onContextMenu={(e) => e.preventDefault()}>
      <GlobalShortcuts />
      <SplashIntro />
      <div>
        <ConnectedTitleBar />
        <FlatpakWarningBanner />
        <ConnectedTopBar />
      </div>
      <StreamResolver />
      <SoundProvider>
        <PlayerWorkspace>
          {isMobileEnv() &&
            (!leftSidebar.isCollapsed || !rightSidebar.isCollapsed) && (
              <div
                className="fixed inset-0 z-30 bg-black/40"
                onClick={closeMobileDrawers}
              />
            )}
          <PlayerWorkspace.LeftSidebar
            width={leftSidebar.width}
            isCollapsed={leftSidebar.isCollapsed}
            onWidthChange={setLeftSidebarWidth}
            onToggle={toggleLeftSidebar}
          >
            <SidebarNavigation isCompact={leftSidebar.isCollapsed}>
              <div
                className="flex flex-1 flex-col gap-2 overflow-y-auto"
                onClick={handleNavClick}
              >
                <SidebarNavigationItem
                  to="/dashboard"
                  icon={<GaugeIcon />}
                  label={t('dashboard')}
                />
                <SidebarNavigationItem
                  to="/playlists"
                  icon={<ListMusicIcon />}
                  label={t('playlists')}
                />
                <SidebarNavigationItem
                  to="/favorites/albums"
                  icon={<DiscIcon />}
                  label={t('favoriteAlbums')}
                />
                <SidebarNavigationItem
                  to="/favorites/tracks"
                  icon={<MusicIcon />}
                  label={t('favoriteTracks')}
                />
                <SidebarNavigationItem
                  to="/favorites/artists"
                  icon={<UserIcon />}
                  label={t('favoriteArtists')}
                />
                <SidebarNavigationItem
                  to="/history"
                  icon={<HistoryIcon />}
                  label={t('history')}
                />
                <SidebarNavigationItem
                  to="/lyrics"
                  icon={<MicVocalIcon />}
                  label={t('lyrics')}
                />
                <SidebarNavigationItem
                  to="/sources"
                  icon={<CableIcon />}
                  label={t('sources')}
                />
                <CustomViewSidebarEntries />
              </div>
              <SidebarNavigationItem
                icon={<SparklesIcon />}
                label="Sonarium Hub"
                onClick={() => openDesktopHub('spotify')}
              />
              <SidebarNavigationItem
                icon={<SlidersHorizontalIcon />}
                label="Audio DSP"
                onClick={() => openDesktopHub('dsp')}
              />
              <SidebarNavigationItem
                icon={<SettingsIcon />}
                label={tPrefs('title')}
                onClick={() => openSettings()}
              />
            </SidebarNavigation>
          </PlayerWorkspace.LeftSidebar>

          <PlayerWorkspace.Main>
            <RouteTransition />
          </PlayerWorkspace.Main>

          <PlayerWorkspace.RightSidebar
            width={rightSidebar.width}
            isCollapsed={rightSidebar.isCollapsed}
            onWidthChange={setRightSidebarWidth}
            onToggle={toggleRightSidebar}
            headerActions={<QueueHeaderActions />}
            footer={<ConnectedStreamVerification />}
          >
            <ConnectedQueuePanel isCollapsed={rightSidebar.isCollapsed} />
          </PlayerWorkspace.RightSidebar>
        </PlayerWorkspace>
      </SoundProvider>

      {isMobileEnv() ? (
        <MobileAndroidShell />
      ) : (
        <>
          <DesktopEnhancementsShell />
          <ConnectedPlayerBar />
        </>
      )}
      <KeypadNavigation />
      <Toaster />
      <ConnectedSettingsModal />
      <DevTools />
    </PlayerShell>
  );
};

// Route errors used to take the whole tree down with tanstack's unstyled
// default screen, whose Show Error button sat under the status bar where
// it could not be tapped. This one is self-contained, token styled, and
// tappable on phones: safe-area top padding, the message visible, and
// two real ways out (retry the route, or go home).
const RouteErrorScreen = ({ error, reset }: ErrorComponentProps) => {
  const { t } = useTranslation('common');
  const router = useRouter();
  const message = error instanceof Error ? error.message : String(error);

  return (
    <div className="surface-background text-foreground flex h-dvh flex-col items-center justify-center gap-4 px-[clamp(16px,5vw,24px)] pt-[max(1.75rem,env(safe-area-inset-top))] pb-[max(1.5rem,env(safe-area-inset-bottom))] text-center">
      <h1 className="font-heading text-2xl font-extrabold">
        {t('errorRoute.title')}
      </h1>
      <p className="max-w-[420px] text-sm opacity-70">
        {t('errorRoute.description')}
      </p>
      <pre className="border-border surface-input max-h-40 w-full max-w-[560px] overflow-auto rounded-md border-(length:--border-width) p-3 text-left font-mono text-xs [overflow-wrap:anywhere]">
        {error instanceof Error ? error.message : message}
      </pre>
      <div className="flex gap-3">
        <Button onClick={() => reset()}>{t('errorRoute.retry')}</Button>
        <Button
          variant="secondary"
          onClick={() => router.navigate({ to: '/' })}
        >
          {t('errorRoute.home')}
        </Button>
      </div>
    </div>
  );
};

export const Route = createRootRoute({
  component: RootComponent,
  errorComponent: RouteErrorScreen,
});
