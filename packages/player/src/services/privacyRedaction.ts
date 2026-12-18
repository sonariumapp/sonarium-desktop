const URL_PATTERN = /\b(?:https?|wss?):\/\/[^\s"'<>]+/gi;
const TRAILING_PUNCTUATION_PATTERN = /[),.;\]}]+$/;
const HEADER_PATTERN =
  /\b(proxy-authorization|authorization|set-cookie|cookie|x-api-key|x-auth-token)\s*[:=]\s*[^\r\n]+/gi;
const BEARER_PATTERN = /\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{8,}/gi;
const KEY_VALUE_PATTERN =
  /"?\b([A-Za-z0-9_.-]+)"?\s*([:=])\s*(?:"([^"]*)"|'([^']*)'|([^\s&,;}[\]]+))/g;

const isSensitiveKey = (rawKey: string): boolean => {
  const key = rawKey.toLowerCase();
  if (
    /token|secret|passw|cookie|credential|signature/.test(key) ||
    /^pass$/.test(key) ||
    /^auth(?:orization)?$/.test(key) ||
    /^(?:proxy-)?authorization$/.test(key) ||
    /^(?:api[_-]?key|apikey|x-api-key)$/.test(key) ||
    /^(?:sig|pot|policy|key|key-pair-id|session|sessionid|hdnts)$/.test(key) ||
    /^x-amz-(?:signature|credential|security-token)$/.test(key)
  ) {
    return true;
  }
  return false;
};

/**
 * Keep the origin and path useful for debugging while dropping credentials,
 * query strings and fragments, which is where signed URL tokens live.
 */
export const redactUrl = (input: string): string => {
  const trimmed = input.trim();
  if (!trimmed) {
    return input;
  }
  try {
    const url = new URL(trimmed);
    if (
      url.protocol === 'http:' ||
      url.protocol === 'https:' ||
      url.protocol === 'ws:' ||
      url.protocol === 'wss:'
    ) {
      const path = url.pathname || '/';
      const query = url.search ? '?[REDACTED]' : '';
      const hash = url.hash ? '#[REDACTED]' : '';
      return `${url.protocol}//${url.host}${path}${query}${hash}`;
    }
    if (url.protocol === 'blob:' || url.protocol === 'data:') {
      return `${url.protocol}[REDACTED]`;
    }
    if (url.protocol === 'file:') {
      return `file://${url.host}${url.pathname}`;
    }
    return trimmed;
  } catch {
    return trimmed.includes('://') || trimmed.startsWith('//')
      ? '[REDACTED_URL]'
      : trimmed;
  }
};

/**
 * Redact URLs, query strings, bearer credentials and sensitive key/value
 * pairs from arbitrary text before it is logged, displayed or exported.
 */
export const redactSensitiveText = (input: string): string => {
  if (!input) {
    return input;
  }

  const withoutUrls = input.replace(URL_PATTERN, (raw) => {
    const trailing = raw.match(TRAILING_PUNCTUATION_PATTERN)?.[0] ?? '';
    const url = trailing ? raw.slice(0, -trailing.length) : raw;
    return `${redactUrl(url)}${trailing}`;
  });

  const withoutHeaders = withoutUrls.replace(
    HEADER_PATTERN,
    (_match, name: string) => `${name}: [REDACTED]`,
  );

  const withoutBearer = withoutHeaders.replace(
    BEARER_PATTERN,
    (_match, scheme: string) => `${scheme} [REDACTED]`,
  );

  return withoutBearer.replace(
    KEY_VALUE_PATTERN,
    (match, key: string, separator: string) =>
      isSensitiveKey(key) ? `${key}${separator}[REDACTED]` : match,
  );
};
