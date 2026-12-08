import { FC, FormEvent, useCallback, useEffect, useState } from 'react';

import { Button, Input } from '@nuclearplayer/ui';

import { getRemoteName, setRemoteToken } from './remoteToken';

type PairingResponse = {
  token: string;
};

const errorMessage = (status: number): string => {
  if (status === 401) {
    return 'That pairing code is wrong or expired. Open the QR code in Nuclear again.';
  }
  if (status === 429) {
    return 'Too many attempts. Wait a minute and try again.';
  }
  return `Pairing failed with status ${status}.`;
};

const submitPairing = async (
  code: string,
  signal?: AbortSignal,
): Promise<PairingResponse> => {
  const response = await fetch('/api/v1/pair', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ code, name: getRemoteName() }),
    signal,
  });
  if (!response.ok) {
    throw new Error(errorMessage(response.status));
  }
  return response.json() as Promise<PairingResponse>;
};

export const RemotePairing: FC<{ onPaired: (token: string) => void }> = ({
  onPaired,
}) => {
  const urlCode =
    typeof window !== 'undefined'
      ? (new URLSearchParams(window.location.search).get('pair') ?? '')
      : '';
  const [code, setCode] = useState(urlCode);
  const [error, setError] = useState('');
  const [pairing, setPairing] = useState(false);

  const pair = useCallback(
    async (value: string) => {
      const trimmed = value.replace(/\D/g, '').slice(0, 6);
      if (trimmed.length !== 6) {
        setError('Enter the 6-digit code from the Nuclear QR popover.');
        return;
      }
      setPairing(true);
      setError('');
      try {
        const result = await submitPairing(trimmed);
        setRemoteToken(result.token);
        onPaired(result.token);
      } catch (pairingError) {
        setError(
          pairingError instanceof Error
            ? pairingError.message
            : String(pairingError),
        );
      } finally {
        setPairing(false);
      }
    },
    [onPaired],
  );

  useEffect(() => {
    if (urlCode) {
      void pair(urlCode);
    }
  }, [urlCode, pair]);

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    void pair(code);
  };

  return (
    <div className="surface-background text-foreground flex h-dvh flex-col items-center justify-center gap-4 px-6 text-center">
      <div className="flex max-w-sm flex-col gap-3">
        <h1 className="font-heading text-2xl font-extrabold">
          Pair with Sonarium
        </h1>
        <p className="text-sm opacity-70">
          Scan the QR code in Nuclear, or enter the 6-digit pairing code shown
          next to it.
        </p>
        <form className="mt-2 flex flex-col gap-2" onSubmit={handleSubmit}>
          <Input
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
            placeholder="000000"
            value={code}
            onChange={(event) => setCode(event.target.value)}
            className="text-center font-mono text-lg tracking-[0.3em]"
          />
          <Button type="submit" disabled={pairing} className="justify-center">
            {pairing ? 'Pairing…' : 'Pair this device'}
          </Button>
        </form>
        {error && (
          <p className="text-accent-red text-xs" role="alert">
            {error}
          </p>
        )}
      </div>
    </div>
  );
};
