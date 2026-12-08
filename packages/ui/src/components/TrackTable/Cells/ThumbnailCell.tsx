import { CellContext } from '@tanstack/react-table';

import { Artwork, Track } from '@nuclearplayer/model';

export const ThumbnailCell = <T extends Track>({
  getValue,
}: CellContext<T, Artwork>) => {
  return (
    <td className="w-10 text-center md:w-12">
      <div className="flex w-full justify-center py-1">
        <img
          className="size-10 min-w-10 rounded-sm object-cover md:size-11 md:min-w-11"
          src={getValue()?.url}
          loading="lazy"
          decoding="async"
        />
      </div>
    </td>
  );
};
