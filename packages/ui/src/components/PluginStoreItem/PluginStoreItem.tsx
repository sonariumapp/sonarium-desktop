import { Check, Download } from 'lucide-react';
import { ComponentProps, FC, ReactNode } from 'react';

import { cn } from '../../utils';
import { Box } from '../Box';
import { Button } from '../Button';
import { Loader } from '../Loader';
import { PluginStoreItemSkeleton } from './PluginStoreItemSkeleton';

type PluginStoreItemProps = Omit<ComponentProps<'div'>, 'children'> & {
  name: string;
  description: string;
  author: string;
  icon?: ReactNode;
  // TODO: Remove category after registry migration to categories
  category?: string;
  categories?: string[];
  version?: string;
  isInstalled?: boolean;
  isInstalling?: boolean;
  onInstall: () => void;
  labels?: {
    install?: string;
    installing?: string;
    installed?: string;
    by?: string;
  };
};

const PluginStoreItemBase: FC<PluginStoreItemProps> = ({
  name,
  description,
  author,
  icon,
  category,
  categories,
  version,
  isInstalled = false,
  isInstalling = false,
  onInstall,
  labels = {},
  className,
  ...props
}) => {
  const {
    install = 'Install',
    installing = 'Installing',
    installed = 'Installed',
    by = 'by',
  } = labels;
  const pluginCategories = categories ?? (category ? [category] : []);

  return (
    <Box
      data-testid="plugin-store-item"
      variant="tertiary"
      className={cn(
        'flex-row flex-wrap items-center justify-between gap-2 sm:flex-nowrap sm:gap-4',
        className,
      )}
      {...props}
    >
      <div className="flex min-w-0 flex-1 items-start gap-3">
        {icon && (
          <Box
            data-testid="plugin-store-item-icon"
            variant="tertiary"
            className="h-12 w-12 shrink-0 items-center justify-center overflow-hidden p-0"
          >
            {icon}
          </Box>
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <h3 className="text-foreground flex flex-wrap items-baseline gap-2 text-lg leading-tight font-bold break-words select-none">
            <span
              className="min-w-0 break-words"
              data-testid="plugin-store-item-name"
            >
              {name}
            </span>
            <p className="text-muted-foreground min-w-0 text-sm font-normal break-words select-none">
              <span className="mr-1 opacity-60">{by}</span>
              <span data-testid="plugin-store-item-author">{author}</span>
            </p>
          </h3>
          <p
            data-testid="plugin-store-item-description"
            className="text-muted-foreground line-clamp-2 text-sm"
          >
            {description}
          </p>
          {(version || pluginCategories.length > 0) && (
            <div className="text-muted-foreground flex flex-wrap items-center gap-x-2 gap-y-0.5 text-sm">
              {version && (
                <span
                  data-testid="plugin-store-item-version"
                  className="font-medium"
                >
                  v{version}
                </span>
              )}
              {version && pluginCategories[0] && <span aria-hidden>·</span>}
              {pluginCategories[0] && <span>{pluginCategories[0]}</span>}
              {pluginCategories.length > 1 && (
                <span>+{pluginCategories.length - 1}</span>
              )}
            </div>
          )}
        </div>
      </div>

      <div className="shrink-0">
        {isInstalling ? (
          <Button disabled className="w-28">
            <Loader size="sm" />
            <span className="ml-2">{installing}</span>
          </Button>
        ) : isInstalled ? (
          <Button disabled className="w-28">
            <Check size={16} />
            <span className="ml-2">{installed}</span>
          </Button>
        ) : (
          <Button onClick={onInstall} className="w-28">
            <Download size={16} />
            <span className="ml-2">{install}</span>
          </Button>
        )}
      </div>
    </Box>
  );
};

export const PluginStoreItem = Object.assign(PluginStoreItemBase, {
  Skeleton: PluginStoreItemSkeleton,
});
