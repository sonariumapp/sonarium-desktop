import { FC, useEffect } from 'react';

import { ThemeController } from '@nuclearplayer/ui';

import { useEffectiveDarkMode } from '../hooks/useEffectiveDarkMode';
import { haptic } from '../services/androidMediaBridge';

export const ConnectedThemeController: FC = () => {
  const { mode, effectiveIsDark, setMode } = useEffectiveDarkMode();

  useEffect(() => {
    try {
      window.NuclearAndroid?.setLightSystemBars?.(!effectiveIsDark);
    } catch {
      // Native bridge can be missing during reload; the bars keep their
      // previous appearance instead of taking the app down.
    }
  }, [effectiveIsDark]);

  return (
    <ThemeController
      mode={mode}
      onModeChange={setMode}
      isDark={effectiveIsDark}
      onPointerDown={() => haptic('light')}
      className="relative justify-self-end after:absolute after:-inset-x-1 after:-inset-y-2.5 after:rounded-full after:content-['']"
    />
  );
};
