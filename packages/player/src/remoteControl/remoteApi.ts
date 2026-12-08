import { authHeaders, getRemoteToken, isUnauthorized } from './remoteToken';

export const fetchJSON = async <T>(path: string): Promise<T> => {
  const response = await fetch(path, {
    headers: authHeaders(),
  });

  if (!response.ok) {
    if (isUnauthorized(response)) {
      throw new Error('unauthorized');
    }
    throw new Error(`${path} returned ${response.status}`);
  }

  return response.json() as Promise<T>;
};

export const hasRemoteToken = (): boolean => getRemoteToken().length > 0;
