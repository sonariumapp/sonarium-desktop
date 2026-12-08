import { afterEach, describe, expect, it, vi } from 'vitest';

import { shuffleWeight, weightedShufflePick } from './shuffleMode';

// Deterministic LCG so statistical expectations hold on every run.
const seededRng = (seed: number) => {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) % 4294967296;
    return state / 4294967296;
  };
};

const playCountsFrom = (plays: Record<string, number>) =>
  new Map(Object.entries(plays));

describe('shuffleWeight', () => {
  it('is uniform in random mode regardless of play counts', () => {
    expect(shuffleWeight(0, 'random')).toBe(1);
    expect(shuffleWeight(50, 'random')).toBe(1);
  });

  it('drops with play count in explore mode', () => {
    expect(shuffleWeight(0, 'explore')).toBe(1);
    expect(shuffleWeight(1, 'explore')).toBe(0.5);
    expect(shuffleWeight(9, 'explore')).toBe(0.1);
  });

  it('drops more slowly with play count in balanced mode', () => {
    expect(shuffleWeight(0, 'balanced')).toBe(1);
    expect(shuffleWeight(3, 'balanced')).toBe(0.5);
    expect(shuffleWeight(3, 'balanced')).toBeGreaterThan(
      shuffleWeight(3, 'explore'),
    );
  });
});

describe('weightedShufflePick', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('puts the least-played items first in explore mode', () => {
    const counts = playCountsFrom({ often: 100, rarely: 1, never: 0 });
    const pick = weightedShufflePick(counts, 'explore', () => 0.5);

    expect(pick(['often', 'never', 'rarely'])).toEqual([
      'never',
      'rarely',
      'often',
    ]);
  });

  it('prefers the least-played item in balanced mode, more weakly', () => {
    const counts = playCountsFrom({ often: 50, never: 0 });
    const firstPicks = { often: 0, never: 0 };
    for (let trial = 0; trial < 4000; trial++) {
      const [first] = weightedShufflePick(
        counts,
        'balanced',
        Math.random,
      )(['often', 'never']);
      firstPicks[first] += 1;
    }

    // Weights 1 and 1/sqrt(51) give the fresh track roughly a 0.88 chance to
    // lead: a clear edge, not the near-lock of explore mode.
    expect(firstPicks.never).toBeGreaterThan(3200);
    expect(firstPicks.never).toBeLessThan(3800);
  });

  it('nearly locks the least-played item to the front in explore mode', () => {
    const counts = playCountsFrom({ often: 50, never: 0 });
    const firstPicks = { often: 0, never: 0 };
    for (let trial = 0; trial < 4000; trial++) {
      const [first] = weightedShufflePick(
        counts,
        'explore',
        Math.random,
      )(['often', 'never']);
      firstPicks[first] += 1;
    }

    // Weights 1 and 1/51 give the fresh track roughly a 0.98 chance to lead.
    expect(firstPicks.never).toBeGreaterThan(3850);
  });

  it('keeps random mode uniform, ignoring play counts', () => {
    const counts = playCountsFrom({ often: 50, never: 0 });
    const firstPicks = { often: 0, never: 0 };
    for (let trial = 0; trial < 4000; trial++) {
      const [first] = weightedShufflePick(
        counts,
        'random',
        Math.random,
      )(['often', 'never']);
      firstPicks[first] += 1;
    }

    expect(firstPicks.never).toBeGreaterThan(1700);
    expect(firstPicks.never).toBeLessThan(2300);
  });

  it('returns a permutation of the input for every mode', () => {
    const counts = playCountsFrom({ a: 0, b: 3, c: 12, d: 1 });
    for (const mode of ['random', 'explore', 'balanced'] as const) {
      const picked = weightedShufflePick(
        counts,
        mode,
        seededRng(42),
      )(['a', 'b', 'c', 'd']);
      expect([...picked].sort()).toEqual(['a', 'b', 'c', 'd']);
    }
  });

  it('is deterministic given the same rng stream', () => {
    const counts = playCountsFrom({ a: 0, b: 3, c: 12, d: 1 });
    expect(
      weightedShufflePick(
        counts,
        'explore',
        seededRng(7),
      )(['a', 'b', 'c', 'd']),
    ).toEqual(
      weightedShufflePick(
        counts,
        'explore',
        seededRng(7),
      )(['a', 'b', 'c', 'd']),
    );
  });

  it('treats items without a play count as never played', () => {
    const counts = new Map<string, number>();
    const pick = weightedShufflePick(counts, 'explore', () => 0.5);

    expect(pick(['x', 'y', 'z'])).toEqual(['x', 'y', 'z']);
  });
});
