import { FC } from 'react';

import { cn } from '../../utils';
import {
  PlayerWorkspaceSidebar,
  PlayerWorkspaceSidebarPropsBase,
} from './PlayerWorkspaceSidebar';

export const PlayerWorkspaceLeftSidebar: FC<
  PlayerWorkspaceSidebarPropsBase
> = ({ children, ...props }) => {
  return (
    <PlayerWorkspaceSidebar
      side="left"
      {...props}
      className={cn(props.className, 'col-start-1 row-start-1 p-2')}
    >
      {children}
    </PlayerWorkspaceSidebar>
  );
};
