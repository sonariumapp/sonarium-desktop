/**
 * Some Android WebViews (seen on Android 17 / Chrome 156) never attach a
 * CSSStyleSheet to <style> elements created after the document loaded, and
 * block data: stylesheets. Themes, Sonner and plugins all inject CSS that way,
 * so their rules silently disappear. Constructed stylesheets bypass that
 * restriction, so adopt any <style> that failed to produce a sheet.
 */
const adopted = new WeakMap<HTMLStyleElement, CSSStyleSheet>();
const lastCss = new WeakMap<HTMLStyleElement, string>();

const canAdopt = (): boolean =>
  typeof document !== 'undefined' &&
  typeof CSSStyleSheet !== 'undefined' &&
  'replaceSync' in CSSStyleSheet.prototype &&
  'adoptedStyleSheets' in document;

const adopt = (style: HTMLStyleElement): void => {
  if (style.sheet) {
    return;
  }
  const css = style.textContent ?? '';
  if (!css.trim()) {
    return;
  }
  const existing = adopted.get(style);
  if (existing) {
    if (lastCss.get(style) !== css) {
      existing.replaceSync(css);
      lastCss.set(style, css);
    }
    return;
  }
  try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    adopted.set(style, sheet);
    lastCss.set(style, css);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  } catch {
    // Ignore invalid CSS; the original style element stays as a fallback.
  }
};

const scan = (root: ParentNode): void => {
  root.querySelectorAll('style').forEach((style) => adopt(style));
};

export const installDynamicStyleAdoption = (): void => {
  if (!canAdopt() || typeof MutationObserver === 'undefined') {
    return;
  }
  scan(document);
  const observer = new MutationObserver((mutations) => {
    for (const mutation of mutations) {
      if (mutation.type === 'childList') {
        mutation.addedNodes.forEach((node) => {
          if (node instanceof HTMLStyleElement) {
            adopt(node);
          } else if (node instanceof Element) {
            scan(node);
          }
        });
        mutation.removedNodes.forEach((node) => {
          if (!(node instanceof Element)) {
            return;
          }
          const styles =
            node instanceof HTMLStyleElement
              ? [node]
              : Array.from(node.querySelectorAll('style'));
          for (const style of styles) {
            const sheet = adopted.get(style);
            if (!sheet) {
              continue;
            }
            document.adoptedStyleSheets = document.adoptedStyleSheets.filter(
              (candidate) => candidate !== sheet,
            );
            adopted.delete(style);
            lastCss.delete(style);
          }
        });
        const parent = mutation.target;
        if (parent instanceof HTMLStyleElement) {
          adopt(parent);
        }
      } else if (
        mutation.type === 'characterData' &&
        mutation.target.parentElement instanceof HTMLStyleElement
      ) {
        adopt(mutation.target.parentElement);
      }
    }
  });
  observer.observe(document.head, {
    childList: true,
    subtree: true,
    characterData: true,
  });
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    characterData: true,
  });
};
