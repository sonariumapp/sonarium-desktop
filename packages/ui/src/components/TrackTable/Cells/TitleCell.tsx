import { CellContext } from '@tanstack/react-table';
import { EllipsisVertical, Plus } from 'lucide-react';
import { FC, forwardRef } from 'react';

import { cleanTitle, Track } from '@nuclearplayer/model';

import { Button } from '../../Button';
import { useTrackTableContext } from '../TrackTableContext';
import { ContextMenuWrapperProps } from '../types';

type TitleCellMeta = {
  displayQueueControls?: boolean;
  onAddToQueue?: (track: Track) => void;
  ContextMenuWrapper?: FC<ContextMenuWrapperProps>;
};

type AddToQueueButtonProps = {
  label: string;
  onClick: () => void;
};

const AddToQueueButton: FC<AddToQueueButtonProps> = ({ label, onClick }) => (
  <Button
    data-testid="add-to-queue-button"
    size="icon-sm"
    variant="text"
    // Visible on touch like the context-menu button: hover-only reveal leaves
    // an invisible control on phones (R-26).
    className="opacity-0 transition-none group-hover:opacity-100 max-md:opacity-100"
    onClick={(e) => {
      e.stopPropagation();
      onClick();
    }}
    aria-label={label}
  >
    <Plus size={16} />
  </Button>
);

type ContextMenuButtonProps = {
  label: string;
};

const isMobileEnv = () =>
  typeof window !== 'undefined' &&
  (window.innerWidth < 768 ||
    (typeof navigator !== 'undefined' && /Android/i.test(navigator.userAgent)));

const ContextMenuButton = forwardRef<HTMLElement, ContextMenuButtonProps>(
  function ContextMenuButton({ label, ...props }, ref) {
    const isMobile = isMobileEnv();
    return (
      <Button
        {...props}
        ref={ref}
        data-testid="track-context-menu-button"
        size="icon-sm"
        variant="text"
        className={
          isMobile
            ? 'opacity-100'
            : 'transition-none group-hover:opacity-100 max-md:opacity-100 md:opacity-0'
        }
        onClick={(e) => e.stopPropagation()}
        aria-label={label}
      >
        <EllipsisVertical size={16} />
      </Button>
    );
  },
);

export const TitleCell = <T extends Track>({
  getValue,
  row,
  table,
}: CellContext<T, string | number | undefined>) => {
  const meta = table.options.meta as TitleCellMeta | undefined;
  const { actions, labels } = useTrackTableContext<T>();
  const showControls = meta?.displayQueueControls;
  const ContextMenuWrapper = meta?.ContextMenuWrapper;
  const track = row.original;
  const hasAddToQueue = Boolean(meta?.onAddToQueue);
  const hasContextMenu = Boolean(ContextMenuWrapper);
  const hasActions = hasAddToQueue || hasContextMenu;
  const artistName = track.artists?.map((a) => a.name).join(', ');
  const isMobile = isMobileEnv();

  return (
    <td className="truncate px-2">
      <div className="flex items-center justify-between gap-2">
        <button
          className="min-w-0 flex-1 cursor-pointer truncate py-1.5 text-left hover:underline md:py-2"
          onClick={(e) => {
            e.stopPropagation();
            actions.onPlayNow?.(track);
          }}
        >
          <div className="truncate text-[13px] leading-tight font-semibold md:text-sm md:font-normal">
            {cleanTitle(getValue() as string | undefined)}
          </div>
          {artistName && (
            <div
              className={
                isMobile
                  ? 'text-muted-foreground/75 truncate text-[11px] leading-tight'
                  : 'text-muted-foreground/75 truncate text-[11px] leading-tight md:hidden'
              }
            >
              {artistName}
            </div>
          )}
        </button>
        {showControls && hasActions && (
          <div className="flex items-center gap-1">
            {hasAddToQueue && (
              <AddToQueueButton
                label={labels.addToQueue}
                onClick={() => meta?.onAddToQueue?.(track)}
              />
            )}
            {ContextMenuWrapper && (
              <ContextMenuWrapper track={track}>
                <ContextMenuButton label={labels.trackOptions} />
              </ContextMenuWrapper>
            )}
          </div>
        )}
      </div>
    </td>
  );
};
