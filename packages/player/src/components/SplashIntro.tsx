import { FC, useEffect, useState } from 'react';

import { isAndroidRuntime } from '../utils/runtime';

/**
 * Short, local-only launch mark. The native splash already covers the
 * pre-WebView frame with the same background; this carries the sonar pulse
 * through until the first route is painted. No network, no asset fetch beyond
 * the bundled SVG.
 */
export const SplashIntro: FC = () => {
  const [visible, setVisible] = useState(true);
  const enabled = isAndroidRuntime();

  useEffect(() => {
    if (!enabled) {
      return;
    }
    const reduce = window.matchMedia?.(
      '(prefers-reduced-motion: reduce)',
    )?.matches;
    const timer = window.setTimeout(
      () => setVisible(false),
      reduce ? 350 : 900,
    );
    return () => window.clearTimeout(timer);
  }, [enabled]);

  if (!enabled || !visible) {
    return null;
  }

  return (
    <div
      data-testid="splash-intro"
      aria-hidden="true"
      className="bg-background pointer-events-none fixed inset-0 z-[9999] flex items-center justify-center"
    >
      <div className="relative flex size-40 items-center justify-center">
        <span className="nuclear-sonar absolute size-24 rounded-full border-2 border-white/20" />
        <span className="nuclear-sonar nuclear-sonar-delay absolute size-24 rounded-full border-2 border-white/10" />
        <img
          src="/sonarium-logo.svg"
          alt=""
          width={96}
          height={96}
          className="relative size-24 drop-shadow-[0_10px_30px_rgba(0,0,0,0.45)]"
        />
      </div>
    </div>
  );
};
