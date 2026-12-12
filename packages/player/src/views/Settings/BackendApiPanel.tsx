import { useEffect, useState } from 'react';

import { Button } from '@nuclearplayer/ui';

import {
  BACKEND_API_ENABLED_SETTING,
  BACKEND_API_URL_SETTING,
  getBackendBaseUrl,
  isInsecureRemoteBackendUrl,
} from '../../services/backendApi';
import { useBackendApiStore } from '../../stores/backendApiStore';
import { useSettingsStore } from '../../stores/settingsStore';

export const BackendApiPanel = () => {
  const [pairingInput, setPairingInput] = useState('');
  const enabled = useSettingsStore(
    (s) => s.values[BACKEND_API_ENABLED_SETTING] === true,
  );
  // Subscribe to URL changes so the displayed server updates live.
  useSettingsStore((s) => s.values[BACKEND_API_URL_SETTING]);

  const {
    status,
    error,
    accountId,
    devices,
    pairingCode,
    pairingExpiresAt,
    createAccount,
    pairWithCode,
    generatePairingCode,
    refreshAccount,
    disconnect,
  } = useBackendApiStore();

  useEffect(() => {
    if (enabled) {
      void refreshAccount();
    }
  }, [enabled, refreshAccount]);

  if (!enabled) {
    return null;
  }

  const baseUrl = getBackendBaseUrl();
  const insecure = isInsecureRemoteBackendUrl(baseUrl);
  const isPaired = Boolean(accountId);
  const isBusy = status === 'connecting';

  return (
    <div
      className="border-border bg-muted/40 mt-6 flex flex-col gap-3 rounded-lg border px-4 py-3 text-sm"
      data-testid="backend-api-panel"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col">
          <span className="font-medium">Sonarium API Device Pairing</span>
          <span className="text-muted-foreground text-xs">
            Server: {baseUrl} · Status: {status}
            {accountId ? ` · Account: ${accountId.slice(0, 8)}…` : ''}
            {devices.length > 0 ? ` · ${devices.length} device(s)` : ''}
          </span>
        </div>
      </div>

      {insecure && (
        <div className="text-destructive text-xs" role="alert">
          Plain http:// is only allowed for localhost. Use an https:// URL for
          remote servers, otherwise requests will be blocked.
        </div>
      )}

      {error && (
        <div className="text-destructive text-xs" role="alert">
          {error}
        </div>
      )}

      {!isPaired ? (
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="default"
            size="sm"
            disabled={isBusy}
            onClick={() => void createAccount()}
          >
            Create Account
          </Button>
          <input
            type="text"
            inputMode="numeric"
            maxLength={6}
            placeholder="6-digit pairing code"
            value={pairingInput}
            onChange={(e) => setPairingInput(e.target.value)}
            className="border-border bg-background rounded border px-2.5 py-1 text-xs"
          />
          <Button
            variant="secondary"
            size="sm"
            disabled={isBusy || pairingInput.trim().length !== 6}
            onClick={() => void pairWithCode(pairingInput)}
          >
            Pair Device
          </Button>
        </div>
      ) : (
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={isBusy}
            onClick={() => void generatePairingCode()}
          >
            Generate Pairing Code
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={isBusy}
            onClick={() => void disconnect()}
          >
            Disconnect
          </Button>
        </div>
      )}

      {pairingCode && (
        <div className="border-border bg-background/60 rounded border px-3 py-2 text-xs">
          Pairing code:{' '}
          <strong className="font-mono text-sm tracking-widest">
            {pairingCode}
          </strong>
          {pairingExpiresAt && (
            <span className="text-muted-foreground ml-2">
              (expires {new Date(pairingExpiresAt).toLocaleTimeString()})
            </span>
          )}
        </div>
      )}
    </div>
  );
};
