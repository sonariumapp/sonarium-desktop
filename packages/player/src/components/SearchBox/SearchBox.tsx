import { Search, X } from 'lucide-react';
import { FC } from 'react';
import { useTranslation } from 'react-i18next';

import { Button, Input } from '@nuclearplayer/ui';

import { SearchBoxPopover } from './SearchBoxPopover';
import { useSearchBox } from './useSearchBox';

export const SearchBox: FC = () => {
  const { t } = useTranslation('search');
  const {
    query,
    setQuery,
    inputRef,
    isPopoverOpen,
    openPopover,
    closePopover,
    handleKeyDown,
    clear,
    submit,
    popover,
  } = useSearchBox();

  return (
    <form
      role="search"
      className="relative w-full"
      onSubmit={(event) => {
        event.preventDefault();
        if (popover.highlightedIndex >= 0) {
          return;
        }
        submit();
      }}
    >
      <Search className="text-muted-foreground pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2" />
      <Input
        ref={inputRef}
        enterKeyHint="search"
        autoComplete="off"
        data-testid="search-box"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={handleKeyDown}
        onFocus={openPopover}
        onBlur={closePopover}
        placeholder={t('placeholder')}
        tone="secondary"
        // 44px tall on phones: top-bar search is a primary touch control
        className="h-8 px-8 max-md:h-11"
      />
      {query.length > 0 && (
        <Button
          data-testid="search-box-clear"
          variant="text"
          onClick={clear}
          // after: extends the 24px icon to a 44px touch target without shifting visual centering
          className="after:content-[''] after:absolute after:-inset-2.5 absolute top-1/2 right-1 size-6 -translate-y-1/2 justify-center p-0"
        >
          <X className="size-4" />
        </Button>
      )}
      <SearchBoxPopover
        isOpen={isPopoverOpen}
        recentSearches={popover.recentSearches}
        highlightedIndex={popover.highlightedIndex}
        onHighlight={popover.highlightIndex}
        onSelect={popover.select}
        onClearHistory={popover.clearHistory}
      />
    </form>
  );
};
