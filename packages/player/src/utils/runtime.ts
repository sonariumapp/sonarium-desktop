/**
 * Detects Linux WebKitGTK runtime (Tauri desktop WebView on Linux),
 * excluding Chromium/Android/jsdom environments.
 *
 * WebKitGTK's GStreamer `AudioSourceProviderGStreamer` corrupts active
 * `<audio>` pipelines on `currentTime` seeks when Web Audio DSP is attached;
 * callers use this check to isolate seek workarounds to that runtime.
 */
export const isLinuxWebKitRuntime = (
  userAgent = typeof navigator !== 'undefined' ? navigator.userAgent : '',
): boolean =>
  /Linux/i.test(userAgent) &&
  /AppleWebKit/i.test(userAgent) &&
  !/Android|Chrome|Chromium|Edg|jsdom/i.test(userAgent);

/**
 * Detects Android (Tauri mobile WebView) via the user agent.
 *
 * Window size is deliberately ignored: a narrow desktop window must not
 * flip android-only gating (plugin store restrictions, platform filtering).
 */
export const isAndroidRuntime = (
  userAgent = typeof navigator !== 'undefined' ? navigator.userAgent : '',
): boolean => /Android/i.test(userAgent);

/**
 * Detects Android TV / Google TV via the native Leanback/UiMode bridge,
 * the root DOM marker attribute, or known TV user-agent tokens.
 */
export const isAndroidTvRuntime = (
  userAgent = typeof navigator !== 'undefined' ? navigator.userAgent : '',
): boolean => {
  try {
    if (
      typeof window !== 'undefined' &&
      typeof window.NuclearAndroid?.isTvDevice === 'function' &&
      window.NuclearAndroid.isTvDevice()
    ) {
      return true;
    }
  } catch {
    // Ignore bridge lookup errors during early startup or tests
  }
  if (
    typeof document !== 'undefined' &&
    document.documentElement?.getAttribute('data-android-tv') === 'true'
  ) {
    return true;
  }
  return (
    isAndroidRuntime(userAgent) &&
    /\b(AFT[A-Z0-9]+|Android\s*TV|GoogleTV|BRAVIA|MIBOX|SHIELD|Chromecast|SmartTV|Leanback)\b/i.test(
      userAgent,
    )
  );
};

/** Detects Android phones/tablets (non-TV Android devices). */
export const isAndroidPhoneRuntime = (
  userAgent = typeof navigator !== 'undefined' ? navigator.userAgent : '',
): boolean => isAndroidRuntime(userAgent) && !isAndroidTvRuntime(userAgent);
