import { PanelLeft, PanelRight } from 'lucide-react';
import { motion } from 'motion/react';
import { FC, ReactNode, useRef } from 'react';

import { cn } from '../../utils';
import { Button } from '../Button';
import { SIDEBAR_CONFIG } from './constants';
import { useSidebarResize } from './hooks';

export type PlayerWorkspaceSidebarPropsBase = {
  children?: ReactNode;
  headerActions?: ReactNode;
  footer?: ReactNode;
  persistentFooter?: ReactNode;
  isCollapsed: boolean;
  width: number;
  onWidthChange: (width: number) => void;
  onToggle: () => void;
  className?: string;
};

type PlayerWorkspaceSidebarProps = PlayerWorkspaceSidebarPropsBase & {
  side: 'left' | 'right';
};

export const PlayerWorkspaceSidebar: FC<PlayerWorkspaceSidebarProps> = ({
  children,
  headerActions,
  footer,
  persistentFooter,
  isCollapsed,
  width,
  onWidthChange,
  onToggle,
  side,
  className = '',
}) => {
  const sidebarRef = useRef<HTMLDivElement>(null);
  const { handleMouseDown, isResizingState } = useSidebarResize(
    width,
    onWidthChange,
    side,
    isCollapsed,
  );

  const isMobile =
    typeof window !== 'undefined' &&
    (window.innerWidth < 768 ||
      (typeof navigator !== 'undefined' &&
        /Android/i.test(navigator.userAgent)));
  if (isMobile && isCollapsed) {
    return (
      <div
        data-testid={`sidebar-${side}`}
        className="w-0 shrink-0 overflow-hidden"
      />
    );
  }
  const currentWidth = isCollapsed
    ? SIDEBAR_CONFIG.COLLAPSED_WIDTH
    : isMobile
      ? Math.min(width, 250)
      : width;

  return (
    <motion.div
      ref={sidebarRef}
      data-testid={`sidebar-${side}`}
      className={cn(
        'border-border relative flex flex-col overflow-hidden',
        {
          'surface-sidebar-left border-r-(length:--border-width)':
            side === 'left',
          'surface-sidebar-right border-l-(length:--border-width)':
            side === 'right',
          'w-0 border-0': isMobile && isCollapsed,
          // No soft shadow on the mobile drawers: the 2px hard border plus the
          // dim overlay already separate them, and a full-height blurred
          // shadow re-rasterizes while the drawer animates (Android WebView).
          'absolute inset-y-0 left-0 z-40':
            isMobile && side === 'left' && !isCollapsed,
          'absolute inset-y-0 right-0 z-40':
            isMobile && side === 'right' && !isCollapsed,
        },
        className,
      )}
      animate={{ width: currentWidth }}
      transition={
        isResizingState
          ? { duration: 0 }
          : {
              type: 'spring',
              stiffness: 300,
              damping: 30,
              mass: 0.8,
            }
      }
    >
      <span
        className={cn('mb-4 flex flex-row items-center', {
          'justify-end': side === 'left',
          'justify-start': side === 'right',
          'px-2 pt-2': !isCollapsed,
        })}
      >
        <Button
          data-testid={`sidebar-toggle-${side}`}
          className={cn('top-2 px-2', {
            'right-1': side === 'left',
            'left-1': side === 'right',
            'mx-1 mt-2': side === 'right' && isCollapsed,
          })}
          size="icon"
          onClick={onToggle}
        >
          {side === 'left' ? <PanelLeft /> : <PanelRight />}
        </Button>
        {!isCollapsed && headerActions && (
          <span className="flex flex-1 items-center justify-end gap-1">
            {headerActions}
          </span>
        )}
      </span>
      <div
        className={cn('flex flex-1 flex-col overflow-hidden', {
          'px-2 pb-2': !isCollapsed,
        })}
      >
        {children}
      </div>

      {!isCollapsed && footer}

      {persistentFooter && (
        <div className="mt-auto flex flex-col items-center gap-2 py-2">
          {persistentFooter}
        </div>
      )}

      {!isCollapsed && (
        <div
          className={cn(
            'absolute top-0 bottom-0 w-1 cursor-col-resize transition-colors',
            side === 'left' ? 'right-0' : 'left-0',
          )}
          onMouseDown={handleMouseDown}
        />
      )}
    </motion.div>
  );
};
