import { useEffect, useState } from 'react';

const readNativePowerSave = (): boolean => {
  try {
    return window.NuclearAndroid?.isPowerSaveMode?.() === true;
  } catch {
    return false;
  }
};

/**
 * Tracks Android's power-save mode so the UI can drop motion and heavy
 * transitions when the OS is trying to keep the device alive.
 */
export const usePowerSaveMode = (): boolean => {
  const [enabled, setEnabled] = useState(readNativePowerSave);

  useEffect(() => {
    window.__NUCLEAR_POWER_SAVE__ = setEnabled;
    const recheck = () => setEnabled(readNativePowerSave());
    document.addEventListener('visibilitychange', recheck);
    window.addEventListener('focus', recheck);
    return () => {
      delete window.__NUCLEAR_POWER_SAVE__;
      document.removeEventListener('visibilitychange', recheck);
      window.removeEventListener('focus', recheck);
    };
  }, []);

  useEffect(() => {
    if (enabled) {
      document.documentElement.setAttribute('data-power-save', 'true');
    } else {
      document.documentElement.removeAttribute('data-power-save');
    }
  }, [enabled]);

  return enabled;
};
