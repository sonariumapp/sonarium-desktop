import {
  ArrowUpCircle,
  EllipsisVertical as EllipsisVerticalIcon,
  RotateCw as RotateCwIcon,
  Settings as SettingsIcon,
  Trash as TrashIcon,
  TriangleAlert as TriangleAlertIcon,
} from 'lucide-react';
import { FC, ReactNode } from 'react';

import { cn } from '../../utils';
import { Badge } from '../Badge';
import { Box } from '../Box';
import { Button } from '../Button';
import { Popover } from '../Popover';

type PluginItemProps = {
  name: string;
  author: string;
  description: string;
  version?: string;
  updateAvailable?: boolean;
  icon?: ReactNode;
  onViewDetails?: () => void;
  className?: string;
  disabled?: boolean;
  warning?: boolean;
  warningText?: string;
  rightAccessory?: ReactNode;
  loadTimeMs?: number;
  onReload?: () => void;
  onRemove?: () => void;
  reloadDisabled?: boolean;
  removeDisabled?: boolean;
  isLoading?: boolean;
  labels?: {
    by?: string;
    updateAvailable?: string;
    details?: string;
    reload?: string;
    remove?: string;
    off?: string;
    moreActions?: string;
  };
};

export const PluginItem: FC<PluginItemProps> = ({
  name,
  author,
  description,
  version,
  updateAvailable = false,
  icon,
  onViewDetails,
  className,
  disabled = false,
  warning = false,
  warningText,
  rightAccessory,
  loadTimeMs,
  onReload,
  onRemove,
  reloadDisabled = false,
  removeDisabled = false,
  isLoading = false,
  labels = {},
}) => {
  const hasMenuActions = Boolean(onViewDetails || onReload || onRemove);

  return (
    <Box
      data-testid="plugin-item"
      data-disabled={disabled || undefined}
      variant={warning ? 'warning' : 'tertiary'}
      className={cn(
        'relative flex min-h-[104px] min-w-0 flex-col gap-2 overflow-hidden p-3 select-none md:min-h-[112px] md:p-4',
        warning && 'cursor-default',
        className,
      )}
      aria-busy={isLoading}
    >
      <div className="flex min-w-0 items-start gap-3">
        {icon && (
          <Box
            variant="tertiary"
            className="h-12 w-12 shrink-0 items-center justify-center overflow-hidden p-0"
          >
            {icon}
          </Box>
        )}

        <div className="min-w-0 flex-1">
          <div className="flex min-w-0 items-center justify-between gap-2">
            <div className="min-w-0 flex-1">
              <h3
                className="text-foreground truncate text-base leading-tight font-bold select-none md:text-lg"
                data-testid="plugin-name"
              >
                {name}
              </h3>
              <div className="mt-0.5 flex min-w-0 items-center gap-2">
                <span className="text-muted-foreground flex min-w-0 items-center gap-1 font-mono text-[11px] opacity-60 select-none">
                  <span className="shrink-0">{labels.by ?? 'by'}</span>
                  <span
                    className="min-w-0 truncate"
                    data-testid="plugin-author"
                  >
                    {author}
                  </span>
                  {version && (
                    <>
                      <span aria-hidden="true" className="shrink-0">
                        ·
                      </span>
                      <span className="shrink-0" data-testid="plugin-version">
                        v{version}
                      </span>
                    </>
                  )}
                  {loadTimeMs && (
                    <>
                      <span
                        aria-hidden="true"
                        className="hidden shrink-0 sm:inline"
                      >
                        ·
                      </span>
                      <span className="hidden shrink-0 sm:inline">
                        {loadTimeMs}ms
                      </span>
                    </>
                  )}
                </span>
                {updateAvailable && (
                  <Badge
                    data-testid="plugin-update-available"
                    variant="pill"
                    color="green"
                    className="shrink-0 gap-1 px-1.5 py-0 text-[10px]"
                  >
                    <ArrowUpCircle size={10} />
                    {labels.updateAvailable ?? 'Update available'}
                  </Badge>
                )}
                {disabled && (
                  <span
                    data-testid="plugin-disabled-badge"
                    className="border-border bg-background text-foreground inline-flex shrink-0 items-center rounded-sm border-(length:--border-width) px-1.5 py-0.5 font-mono text-[10px] leading-none font-bold tracking-wide uppercase select-none"
                  >
                    {labels.off ?? 'OFF'}
                  </span>
                )}
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {rightAccessory && (
                <div
                  className={cn(
                    'flex items-center',
                    isLoading && 'pointer-events-none',
                  )}
                >
                  {rightAccessory}
                </div>
              )}
              {hasMenuActions && (
                <Popover
                  className="relative"
                  panelClassName="surface-background px-0 py-0"
                  trigger={
                    <Button
                      data-testid="plugin-actions-menu"
                      variant="tertiary"
                      size="icon"
                      className="size-11"
                      aria-label={labels.moreActions ?? 'More actions'}
                      disabled={isLoading}
                    >
                      <EllipsisVerticalIcon size={18} />
                    </Button>
                  }
                  anchor="bottom end"
                >
                  <Popover.Menu>
                    {onViewDetails && (
                      <Popover.Item
                        data-testid="plugin-action-view-details"
                        icon={<SettingsIcon size={16} />}
                        onClick={onViewDetails}
                        disabled={disabled || isLoading}
                        className="disabled:cursor-not-allowed disabled:opacity-50"
                      >
                        {labels.details ?? 'Plugin details'}
                      </Popover.Item>
                    )}
                    {onReload && (
                      <Popover.Item
                        data-testid="plugin-action-reload"
                        icon={<RotateCwIcon size={16} />}
                        onClick={onReload}
                        disabled={reloadDisabled || disabled || isLoading}
                        className="disabled:cursor-not-allowed disabled:opacity-50"
                      >
                        {labels.reload ?? 'Reload plugin'}
                      </Popover.Item>
                    )}
                    {onRemove && (
                      <Popover.Item
                        data-testid="plugin-action-remove"
                        intent="danger"
                        icon={<TrashIcon size={16} />}
                        onClick={onRemove}
                        disabled={removeDisabled || isLoading}
                        className="disabled:cursor-not-allowed disabled:opacity-50"
                      >
                        {labels.remove ?? 'Remove plugin'}
                      </Popover.Item>
                    )}
                  </Popover.Menu>
                </Popover>
              )}
            </div>
          </div>

          <p
            data-testid="plugin-description"
            className="text-foreground mt-0.5 line-clamp-2 text-xs leading-snug break-words select-none"
          >
            {description}
          </p>
        </div>
      </div>

      {(warning || warningText) && !isLoading && (
        <div className="text-foreground flex items-center gap-1 text-xs">
          <TriangleAlertIcon size={16} className="shrink-0" />
          <span className="min-w-0 break-words">{warningText}</span>
        </div>
      )}

      {isLoading && (
        <div className="bg-stripes-diagonal absolute right-0 bottom-0 left-0 h-1" />
      )}
    </Box>
  );
};
