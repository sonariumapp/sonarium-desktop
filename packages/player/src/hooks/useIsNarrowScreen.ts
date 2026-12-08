import { useEffect, useState } from 'react';

const queryFor = (maxWidth: number) => `(max-width: ${maxWidth}px)`;

const getMatches = (query: string): boolean =>
  typeof window !== 'undefined' &&
  typeof window.matchMedia === 'function' &&
  window.matchMedia(query).matches;

export const useIsNarrowScreen = (maxWidth = 767): boolean => {
  const query = queryFor(maxWidth);
  const [matches, setMatches] = useState(() => getMatches(query));

  useEffect(() => {
    if (
      typeof window === 'undefined' ||
      typeof window.matchMedia !== 'function'
    ) {
      return;
    }
    const media = window.matchMedia(query);
    const update = () => setMatches(media.matches);
    update();
    media.addEventListener?.('change', update);
    return () => media.removeEventListener?.('change', update);
  }, [query]);

  return matches;
};
