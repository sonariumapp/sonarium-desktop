import { describe, expect, it } from 'vitest';

import { PlayOrder } from './playOrder';
import type { ShufflePick } from './shuffleMode';

const reversePick: ShufflePick = (itemIds) => [...itemIds].reverse();

describe('PlayOrder', () => {
  it('keeps the current item first when shuffling', () => {
    const order = new PlayOrder(['a', 'b', 'c', 'd'], 1, null);

    const shuffled = order.shuffle(reversePick);

    expect(shuffled.itemIds).toEqual(['b', 'd', 'c', 'a']);
    expect(shuffled.cursor).toBe(0);
    expect(shuffled.currentItemId).toBe('b');
    expect(shuffled.playNextTailId).toBeNull();
  });

  it('plays every item once per cycle across a repeat-all wrap', () => {
    let order = new PlayOrder(['a', 'b', 'c', 'd'], 0, null);
    const cycles: string[][] = [];

    for (let cycle = 0; cycle < 2; cycle++) {
      const played = [order.currentItemId!];
      while (order.cursor < order.itemIds.length - 1) {
        order = order.next('all', true, reversePick);
        played.push(order.currentItemId!);
      }
      cycles.push(played);
      order = order.next('all', true, reversePick);
    }

    expect(cycles[0]).toEqual(['a', 'b', 'c', 'd']);
    expect(new Set(cycles[1]!.slice(0, 4)).size).toBe(4);
    expect(cycles[1]![cycles[1]!.length - 1]).toBe(cycles[0]![3]);
    expect(cycles[1]!.slice(0, 4)).toEqual(
      expect.arrayContaining(['a', 'b', 'c']),
    );
    expect(order.cursor).toBe(0);
  });

  it('breaks the last item adjacency in the new repeat-all cycle', () => {
    const order = new PlayOrder(['a', 'b', 'c', 'd'], 3, null);

    const wrapped = order.next('all', true, reversePick);

    expect(wrapped.itemIds).toEqual(['c', 'b', 'a', 'd']);
    expect(wrapped.cursor).toBe(0);
    expect(wrapped.currentItemId).toBe('c');
  });

  it('keeps played items untouched and inserts added tracks into the unplayed remainder', () => {
    const order = new PlayOrder(['a', 'b', 'c', 'd'], 1, null);

    const shuffledIn = order.shuffleIn(['e'], reversePick);

    expect(shuffledIn.itemIds).toEqual(['a', 'b', 'e', 'd', 'c']);
    expect(shuffledIn.cursor).toBe(1);
    expect(shuffledIn.currentItemId).toBe('b');

    let advanced = shuffledIn;
    const played = [advanced.currentItemId!];
    while (advanced.cursor < advanced.itemIds.length - 1) {
      advanced = advanced.next('all', true, reversePick);
      played.push(advanced.currentItemId!);
    }
    expect(played).toEqual(['b', 'e', 'd', 'c']);
  });

  it('does not wrap on repeat-all while shuffle is disabled', () => {
    const order = new PlayOrder(['a', 'b'], 1, null);

    const next = order.next('all', false, reversePick);

    expect(next.cursor).toBe(0);
    expect(next.itemIds).toEqual(['a', 'b']);
  });
});
