import { afterEach, describe, expect, it } from 'vitest';

import { getLanguageDirection, i18n } from '@nuclearplayer/i18n';

import { changeLanguage } from './languageService';

describe('languageService', () => {
  afterEach(async () => {
    await changeLanguage('en_US');
  });

  it('loads Hebrew translations and switches the document to RTL', async () => {
    await changeLanguage('he_IL');

    expect(i18n.language).toBe('he_IL');
    expect(document.documentElement.lang).toBe('he-IL');
    expect(document.documentElement.dir).toBe('rtl');
    expect(i18n.t('common:actions.save')).toBe('שמירה');
  });

  it('switches the document back to LTR for English', async () => {
    await changeLanguage('he_IL');
    await changeLanguage('en_US');

    expect(i18n.language).toBe('en_US');
    expect(document.documentElement.lang).toBe('en-US');
    expect(document.documentElement.dir).toBe('ltr');
  });

  it('detects RTL languages with and without region suffixes', () => {
    expect(getLanguageDirection('he_IL')).toBe('rtl');
    expect(getLanguageDirection('ar-SA')).toBe('rtl');
    expect(getLanguageDirection('en_US')).toBe('ltr');
    expect(getLanguageDirection('ja_JP')).toBe('ltr');
  });

  it('uses natural Hebrew plural forms and translated lyrics strings', async () => {
    await changeLanguage('he_IL');

    expect(i18n.t('playlists:trackCount', { count: 1 })).toBe('רצועה אחת');
    expect(i18n.t('playlists:trackCount', { count: 2 })).toContain('2');
    expect(i18n.t('playlists:trackCount', { count: 20 })).toContain('20');
    expect(i18n.t('common:actions.save')).toBe('שמירה');
    expect(i18n.t('lyrics:noSyncedLyrics')).toBe(
      'לא נמצאו מילים מסונכרנות לרצועה הזו',
    );
    expect(i18n.t('lyrics:floating.hide')).toBe('הסתר מילים חיות צפות');
    expect(i18n.t('lyrics:karaoke.mode')).toBe('מצב קריוקי');
  });
});
