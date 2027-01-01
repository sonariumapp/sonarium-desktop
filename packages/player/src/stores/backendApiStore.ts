import { create } from 'zustand';

import {
  BACKEND_API_ENABLED_SETTING,
  createPairingCode,
  deviceTokenStore,
  getMe,
  registerDevice,
  revokeDevice,
  type DeviceView,
} from '../services/backendApi';
import { Logger } from '../services/logger';
import { useSettingsStore } from './settingsStore';

export type BackendApiStatus =
  'disconnected' | 'connecting' | 'connected' | 'error';

export type BackendApiState = {
  status: BackendApiStatus;
  error: string | null;
  accountId: string | null;
  devices: DeviceView[];
  pairingCode: string | null;
  pairingExpiresAt: string | null;
  createAccount: (deviceName?: string) => Promise<void>;
  pairWithCode: (code: string, deviceName?: string) => Promise<void>;
  generatePairingCode: () => Promise<string>;
  refreshAccount: () => Promise<void>;
  disconnect: () => Promise<void>;
};

const defaultDeviceName = (): string => {
  if (typeof navigator !== 'undefined' && navigator.platform) {
    return `Sonarium Desktop (${navigator.platform})`;
  }
  return 'Sonarium Desktop';
};

export const useBackendApiStore = create<BackendApiState>((set, get) => ({
  status: 'disconnected',
  error: null,
  accountId: null,
  devices: [],
  pairingCode: null,
  pairingExpiresAt: null,

  createAccount: async (deviceName?: string) => {
    set({ status: 'connecting', error: null });
    try {
      const res = await registerDevice({
        name: deviceName?.trim() || defaultDeviceName(),
        platform: 'desktop',
      });
      await useSettingsStore
        .getState()
        .setValue(BACKEND_API_ENABLED_SETTING, true);
      set({ status: 'connected', accountId: res.accountId, error: null });
      await get().refreshAccount();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      Logger.http.error(`Backend API createAccount failed: ${message}`);
      set({ status: 'error', error: message });
    }
  },

  pairWithCode: async (code: string, deviceName?: string) => {
    set({ status: 'connecting', error: null });
    try {
      const res = await registerDevice({
        name: deviceName?.trim() || defaultDeviceName(),
        platform: 'desktop',
        pairingCode: code.trim(),
      });
      await useSettingsStore
        .getState()
        .setValue(BACKEND_API_ENABLED_SETTING, true);
      set({ status: 'connected', accountId: res.accountId, error: null });
      await get().refreshAccount();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      Logger.http.error(`Backend API pairWithCode failed: ${message}`);
      set({ status: 'error', error: message });
    }
  },

  generatePairingCode: async () => {
    set({ error: null });
    try {
      const res = await createPairingCode();
      set({ pairingCode: res.code, pairingExpiresAt: res.expiresAt });
      return res.code;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      Logger.http.error(`Backend API generatePairingCode failed: ${message}`);
      set({ error: message });
      throw error;
    }
  },

  refreshAccount: async () => {
    const token = await deviceTokenStore.getToken();
    if (!token) {
      set({ status: 'disconnected', accountId: null, devices: [] });
      return;
    }
    try {
      const me = await getMe();
      set({
        status: 'connected',
        accountId: me.id,
        devices: me.devices,
        error: null,
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      Logger.http.warn(`Backend API refreshAccount failed: ${message}`);
      set({ status: 'error', error: message });
    }
  },

  disconnect: async () => {
    try {
      if (await deviceTokenStore.getToken()) {
        await revokeDevice();
      }
    } catch (error) {
      Logger.http.warn(
        `Backend API revoke failed (clearing local credentials anyway): ${
          error instanceof Error ? error.message : String(error)
        }`,
      );
      await deviceTokenStore.clearCredentials();
    } finally {
      set({
        status: 'disconnected',
        accountId: null,
        devices: [],
        pairingCode: null,
        pairingExpiresAt: null,
        error: null,
      });
    }
  },
}));
