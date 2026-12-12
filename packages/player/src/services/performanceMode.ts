import { getSetting, useSettingsStore } from '../stores/settingsStore';

const apply = (): void => {
  const enabled = Boolean(getSetting('core.appearance.performanceMode'));
  document.documentElement.dataset.performance = enabled ? 'true' : 'false';
};

export const initPerformanceMode = (): (() => void) => {
  apply();
  return useSettingsStore.subscribe(() => apply());
};
