export type ShuffleMode = 'random' | 'explore' | 'balanced' | 'smart';

export type ShufflePick = (itemIds: string[]) => string[];

/**
 * How strongly an item's play count pulls it toward the back of the shuffle
 * order. A decay of 0 ignores play counts (uniform), 1 gives the strongest
 * preference to the least-played items, 0.5 is the middle weighting.
 */
const MODE_DECAY: Record<ShuffleMode, number> = {
  random: 0,
  balanced: 0.5,
  explore: 1,
  smart: 0.5,
};

export const shuffleWeight = (plays: number, mode: ShuffleMode): number => {
  const decay = MODE_DECAY[mode];
  if (decay === 0) {
    return 1;
  }
  return 1 / Math.pow(plays + 1, decay);
};

/**
 * Weighted sampling without replacement (Efraimidis-Spirakis): every item
 * draws a key of ln(u) / weight and the largest keys lead the order. With
 * uniform weights every permutation is equally likely; with skewed weights
 * rarely-played items land near the front without ever being guaranteed to.
 * Deterministic given the same items, play counts, mode and rng.
 */
export const weightedShufflePick =
  (
    playCounts: Map<string, number>,
    mode: ShuffleMode,
    rng: () => number = Math.random,
  ): ShufflePick =>
  (itemIds) =>
    itemIds
      .map((itemId) => {
        const u = 1 - rng();
        const weight = shuffleWeight(playCounts.get(itemId) ?? 0, mode);
        return { itemId, key: Math.log(u) / weight };
      })
      .sort((a, b) => b.key - a.key)
      .map(({ itemId }) => itemId);
