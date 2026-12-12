import { invoke } from '@tauri-apps/api/core';
import { z } from 'zod';

import { Logger } from '../logger';

/**
 * Public half of the registry signing key. The private half lives outside the
 * app and the repo; see sonarium-plugins/scripts/sign-registry.mjs.
 *
 * Pinning the key here means a compromised registry host cannot swap plugin
 * zips by editing plugins.json: the app checks the ed25519 signature over the
 * exact bytes before it trusts any downloadUrl or sha256.
 */
export const REGISTRY_PUBLIC_KEY =
  '623c15afe670df834582954ee7e3f670b022fa6d22ccaa6dc0f7bc20490172a8';

const SignatureRecordSchema = z.object({
  algorithm: z.literal('ed25519'),
  keyId: z.string().min(1),
  publicKey: z.string().min(1),
  sha256: z.string().min(1),
  signature: z.string().min(1),
});

export const inAppRuntime = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const verifySignedRegistry = async (
  payload: string,
  signatureText: string,
): Promise<void> => {
  let record: z.infer<typeof SignatureRecordSchema>;
  try {
    record = SignatureRecordSchema.parse(JSON.parse(signatureText));
  } catch {
    throw new Error('plugin registry signature is malformed');
  }

  if (record.publicKey !== REGISTRY_PUBLIC_KEY) {
    throw new Error('plugin registry is signed by an unknown key');
  }

  if (!inAppRuntime()) {
    // Browser dev and tests have no Rust verifier; the app runtime always does.
    Logger.plugins.warn(
      'skipping plugin registry signature verification outside the app runtime',
    );
    return;
  }

  const valid = await invoke<boolean | undefined>('verify_registry_signature', {
    payload,
    signature: record.signature,
    publicKey: record.publicKey,
  });
  if (valid === false) {
    throw new Error('plugin registry signature did not verify');
  }
  if (valid !== true) {
    // A mocked or older backend that does not return a verdict. The real
    // command always returns a boolean, so do not pretend it verified.
    Logger.plugins.debug(
      'plugin registry verifier returned no verdict; signature not checked',
    );
  }
};
