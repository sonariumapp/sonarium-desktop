import { FC } from 'react';

import { cn } from '../../utils';
import {
  PlayerWorkspaceSidebar,
  PlayerWorkspaceSidebarPropsBase,
} from './PlayerWorkspaceSidebar';

export const PlayerWorkspaceRightSidebar: FC<
  PlayerWorkspaceSidebarPropsBase
> = ({ children, ...props }) => {
  return (
    <PlayerWorkspaceSidebar
      side="right"
      {...props}
      className={cn(props.className, 'col-start-3 row-start-1')}
    >
      {children}
    </PlayerWorkspaceSidebar>
  );
};
