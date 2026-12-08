import { describe, expect, it } from 'vitest';

import { cleanTitle } from './title';

describe('cleanTitle', () => {
  it('drops a trailing remaster dash', () => {
    expect(cleanTitle('Here Comes The Sun - Remastered 2009')).toBe(
      'Here Comes The Sun',
    );
    expect(cleanTitle('Come Together - 2019 Remaster')).toBe('Come Together');
    expect(cleanTitle('Let It Be - Remastered Version')).toBe('Let It Be');
  });

  it('drops a trailing remaster parenthetical', () => {
    expect(cleanTitle('Abbey Road (Remastered 2009)')).toBe('Abbey Road');
    expect(cleanTitle('1 (Remastered 2015)')).toBe('1');
  });

  it('collapses the whitespace before a trailing remaster marker', () => {
    expect(cleanTitle('Here Comes The Sun   -   Remastered 2009')).toBe(
      'Here Comes The Sun',
    );
    expect(cleanTitle('Abbey Road   (Remastered 2009)')).toBe('Abbey Road');
  });

  it('keeps meaningful edition markers', () => {
    expect(cleanTitle('Blue (Deluxe Edition)')).toBe('Blue (Deluxe Edition)');
    expect(cleanTitle('Live at Wembley')).toBe('Live at Wembley');
  });

  it('handles empty values', () => {
    expect(cleanTitle(undefined)).toBe('');
    expect(cleanTitle('')).toBe('');
  });
});
