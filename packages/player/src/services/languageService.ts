import { Settings } from 'luxon';

import { applyDocumentLanguage, i18n } from '@nuclearplayer/i18n';

import { coreSettingsHost } from './settingsHost';

export const changeLanguage = async (locale: string) => {
  await i18n.changeLanguage(locale);
  Settings.defaultLocale = locale.replaceAll('_', '-');
  applyDocumentLanguage(locale);
};

export const applyLanguageFromSettings = async () => {
  const savedLanguage = await coreSettingsHost.get<string>('general.language');
  if (savedLanguage && typeof savedLanguage === 'string') {
    await changeLanguage(savedLanguage);
  } else {
    applyDocumentLanguage(i18n.resolvedLanguage ?? 'en_US');
  }
};

export const initLanguageWatcher = () => {
  coreSettingsHost.subscribe('general.language', (value) => {
    if (value && typeof value === 'string') {
      void changeLanguage(value);
    }
  });
};
