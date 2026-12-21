import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';

import de_DE from './locales/de_DE.json';
import en_US from './locales/en_US.json';
import es_ES from './locales/es_ES.json';
import fr_FR from './locales/fr_FR.json';
import he_IL from './locales/he_IL.json';
import it_IT from './locales/it_IT.json';
import ja_JP from './locales/ja_JP.json';
import pl_PL from './locales/pl_PL.json';
import pt_BR from './locales/pt_BR.json';
import ru_RU from './locales/ru_RU.json';
import zh_CN from './locales/zh_CN.json';

export const resources = {
  en_US,
  de_DE,
  es_ES,
  fr_FR,
  he_IL,
  it_IT,
  ja_JP,
  pl_PL,
  pt_BR,
  ru_RU,
  zh_CN,
} as const;

i18n.use(initReactI18next).init({
  resources,
  lng: 'en_US',
  fallbackLng: 'en_US',
  defaultNS: 'common',
  ns: [
    'common',
    'navigation',
    'search',
    'artist',
    'themes',
    'settings',
    'dashboard',
    'plugins',
    'streaming',
  ],
  interpolation: {
    escapeValue: false,
  },
  react: {
    useSuspense: true,
  },
});

const RTL_LANGUAGES = new Set([
  'ar',
  'arc',
  'ckb',
  'dv',
  'fa',
  'he',
  'iw',
  'ps',
  'sd',
  'ug',
  'ur',
  'yi',
]);

export const getLanguageDirection = (locale?: string): 'rtl' | 'ltr' => {
  const language = locale ?? i18n.resolvedLanguage ?? i18n.language ?? 'en_US';
  const base = language.toLowerCase().split(/[-_]/)[0];
  return RTL_LANGUAGES.has(base) ? 'rtl' : 'ltr';
};

export const applyDocumentLanguage = (locale?: string) => {
  if (typeof document === 'undefined') {
    return;
  }
  const language = locale ?? i18n.resolvedLanguage ?? i18n.language ?? 'en_US';
  document.documentElement.lang = language.replaceAll('_', '-');
  document.documentElement.dir = getLanguageDirection(language);
};

export default i18n;
