const TOKEN_KEY = 'nuclear.remote.token';
const NAME_KEY = 'nuclear.remote.name';

export const getRemoteToken = (): string => {
  try {
    return localStorage.getItem(TOKEN_KEY) ?? '';
  } catch {
    return '';
  }
};

export const setRemoteToken = (token: string): void => {
  try {
    localStorage.setItem(TOKEN_KEY, token);
  } catch {
    // Storage can be unavailable in private modes.
  }
};

export const clearRemoteToken = (): void => {
  try {
    localStorage.removeItem(TOKEN_KEY);
  } catch {
    // Ignore.
  }
};

export const getRemoteName = (): string => {
  try {
    return localStorage.getItem(NAME_KEY) ?? 'Jam browser';
  } catch {
    return 'Jam browser';
  }
};

export const authHeaders = (): Record<string, string> => {
  const token = getRemoteToken();
  return token ? { Authorization: `Bearer ${token}` } : {};
};

export const withTokenQuery = (url: string): string => {
  const token = getRemoteToken();
  if (!token) {
    return url;
  }
  const separator = url.includes('?') ? '&' : '?';
  return `${url}${separator}token=${encodeURIComponent(token)}`;
};

export const isUnauthorized = (response: Response): boolean => {
  if (response.status !== 401) {
    return false;
  }
  clearRemoteToken();
  if (import.meta.env.MODE !== 'test') {
    window.location.reload();
  }
  return true;
};
