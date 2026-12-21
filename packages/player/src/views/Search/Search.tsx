import { useQuery } from '@tanstack/react-query';
import { useNavigate, useSearch } from '@tanstack/react-router';
import { Search as SearchIcon } from 'lucide-react';
import { FC, useEffect } from 'react';

import { useTranslation } from '@nuclearplayer/i18n';
import { pickArtwork } from '@nuclearplayer/model';
import type {
  MetadataProvider,
  SearchResults,
} from '@nuclearplayer/plugin-sdk';
import {
  Card,
  CardGrid,
  EmptyState,
  Tabs,
  TabsItem,
  ViewShell,
} from '@nuclearplayer/ui';

import { ConnectedTrackTable } from '../../components/ConnectedTrackTable';
import { ErrorState } from '../../components/ErrorState';
import { useActiveProvider } from '../../hooks/useActiveProvider';
import { haptic } from '../../services/androidMediaBridge';
import { metadataHost } from '../../services/metadataHost';
import { SearchEmptyState } from './SearchEmptyState';

const SearchContent: FC<{
  provider: MetadataProvider | undefined;
  isLoading: boolean;
  isError: boolean;
  results: SearchResults | undefined;
  refetch: () => void;
}> = ({ provider, isLoading, isError, results, refetch }) => {
  const { t } = useTranslation('search');
  const navigate = useNavigate();

  if (!provider) {
    return <SearchEmptyState />;
  }

  if (isLoading) {
    return <CardGrid.Skeleton data-testid="search-skeleton" />;
  }

  if (isError) {
    return (
      <ErrorState
        message={t('search:failedToLoad')}
        onRetry={() => void refetch()}
        data-testid="search-error"
      />
    );
  }

  const tabsItems = [
    results?.albums && {
      id: 'albums',
      label: t('search:results.albums'),
      content: (
        <CardGrid>
          {results.albums.map((item) => (
            <Card
              key={item.source.id}
              title={item.title}
              src={pickArtwork(item.artwork, 'cover', 300)?.url}
              onClick={() => {
                haptic('light');
                navigate({ to: `/album/${provider.id}/${item.source.id}` });
              }}
            />
          ))}
        </CardGrid>
      ),
    },
    results?.artists && {
      id: 'artists',
      label: t('search:results.artists'),
      content: (
        <CardGrid>
          {results.artists.map((item) => (
            <Card
              key={item.source.id}
              title={item.name}
              src={pickArtwork(item.artwork, 'cover', 300)?.url}
              onClick={() => {
                haptic('light');
                navigate({ to: `/artist/${provider.id}/${item.source.id}` });
              }}
            />
          ))}
        </CardGrid>
      ),
    },
    results?.tracks && {
      id: 'tracks',
      label: t('search:results.tracks'),
      content: (
        <div className="flex flex-col">
          <ConnectedTrackTable
            features={{ playAll: true, addAllToQueue: true }}
            tracks={results.tracks}
          />
        </div>
      ),
    },
  ].filter(Boolean);

  if (results && tabsItems.length === 0) {
    return (
      <EmptyState
        data-testid="search-no-results"
        icon={<SearchIcon size={48} />}
        title={t('search:noResults')}
        className="flex-1"
      />
    );
  }

  return <Tabs items={tabsItems as TabsItem[]} className="flex-1" />;
};

export const Search: FC = () => {
  const { q } = useSearch({ from: '/search' });
  const { t } = useTranslation('search');
  const query = q ?? '';

  const provider = useActiveProvider('metadata') as
    | MetadataProvider
    | undefined;

  useEffect(() => {
    if (query.trim()) {
      return;
    }
    // The search field lives in the top bar, so focus it when an empty
    // search view is opened from the dashboard.
    const input = document.querySelector<HTMLInputElement>(
      '[data-testid="search-box"]',
    );
    input?.focus();
  }, [query]);

  const {
    data: results,
    isLoading,
    isError,
    refetch,
  } = useQuery<SearchResults>({
    queryKey: ['metadata-search', provider?.id, query],
    queryFn: () =>
      metadataHost.search({
        query,
      }),
    enabled: Boolean(provider && query),
  });

  if (!query.trim()) {
    return (
      <ViewShell data-testid="search-view">
        <EmptyState
          data-testid="search-empty-query"
          icon={<SearchIcon size={48} />}
          title={t('search:start-title')}
          description={t('search:start-description')}
          className="flex-1"
        />
      </ViewShell>
    );
  }

  return (
    <ViewShell data-testid="search-view">
      <SearchContent
        provider={provider}
        isLoading={isLoading}
        isError={isError}
        results={results}
        refetch={refetch}
      />
    </ViewShell>
  );
};
