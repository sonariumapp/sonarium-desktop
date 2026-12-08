import { CellContext } from '@tanstack/react-table';

import { cleanTitle, Track } from '@nuclearplayer/model';

export const TextCell = <T extends Track>({
  getValue,
}: CellContext<T, string | number | undefined>) => (
  <td className="cursor-default truncate px-2">
    <div className="truncate">
      {typeof getValue() === 'string'
        ? cleanTitle(getValue() as string)
        : getValue()}
    </div>
  </td>
);
