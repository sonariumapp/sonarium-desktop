import { useNavigate, useParams } from '@tanstack/react-router';
import { Loader2, PackageX } from 'lucide-react';
import { FC } from 'react';

import { Button, EmptyState, ScrollableArea } from '@nuclearplayer/ui';

import { providersHost } from '../../services/providersHost';
import { useStartupStore } from '../../stores/startupStore';
import { isAndroidRuntime } from '../../utils/runtime';
import { AlbumHeader } from './components/AlbumHeader';
import { AlbumMobileHeader } from './components/AlbumMobileHeader';
import { AlbumMobileTrackList } from './components/AlbumMobileTrackList';
import { AlbumTrackList } from './components/AlbumTrackList';

type AlbumProps = Record<string, never>;

// Same mobile test the shell uses elsewhere (layoutStore, __root.tsx):
// viewport width or an Android UA. 768px is Tailwind's md breakpoint, so the
// component switch and the max-md: utilities agree on which layout is live.
const isMobileViewport = () =>
  typeof window !== 'undefined' &&
  (window.innerWidth < 768 || isAndroidRuntime());

export const Album: FC<AlbumProps> = () => {
  const { providerId, albumId } = useParams({
    from: '/album/$providerId/$albumId',
  });
  const navigate = useNavigate();

  const isMobile = isMobileViewport();
  const isStartingUp = useStartupStore((state) => state.isStartingUp);
  const provider = providersHost.get(providerId, 'metadata');

  if (!provider && isStartingUp) {
    // Deep links render before plugins hydrate. Do not call the provider
    // missing until startup has finished, otherwise a valid album shows the
    // "plugin removed" state forever.
    return (
      <ScrollableArea className="surface-background" data-testid="album-view">
        <div className="flex flex-1 items-center justify-center py-16">
          <Loader2 className="size-6 animate-spin opacity-50" />
        </div>
      </ScrollableArea>
    );
  }

  if (!provider) {
    return (
      <ScrollableArea className="surface-background" data-testid="album-view">
        <EmptyState
          data-testid="album-provider-missing"
          icon={<PackageX size={48} />}
          title="Album unavailable"
          description="This album came from a plugin that is no longer installed. Search again or install the plugin."
          className="flex-1"
          action={
            <Button
              onClick={() => {
                void navigate({ to: '/search' });
              }}
            >
              Search again
            </Button>
          }
        />
      </ScrollableArea>
    );
  }

  return (
    <ScrollableArea className="surface-background" data-testid="album-view">
      {isMobile ? (
        <AlbumMobileHeader providerId={providerId} albumId={albumId} />
      ) : (
        <AlbumHeader providerId={providerId} albumId={albumId} />
      )}
      <div className="h-full p-3 md:p-6">
        {isMobile ? (
          <AlbumMobileTrackList providerId={providerId} albumId={albumId} />
        ) : (
          <AlbumTrackList providerId={providerId} albumId={albumId} />
        )}
      </div>
    </ScrollableArea>
  );
};
