import { useSyncExternalStore } from 'react';

import { redactSensitiveText } from './privacyRedaction';

const MAX_FAILURES = 5;
const MAX_DETAIL_CHARS = 400;

export type DiagnosticFailureKind = 'playback' | 'stream' | 'service';

export type DiagnosticFailure = {
  id: string;
  atIso: string;
  kind: DiagnosticFailureKind;
  code: string;
  message: string;
};

type DiagnosticsState = {
  failures: DiagnosticFailure[];
};

type Listener = () => void;

const INITIAL_STATE: DiagnosticsState = { failures: [] };

let state: DiagnosticsState = INITIAL_STATE;
let failureSeq = 0;
const listeners = new Set<Listener>();

const emit = (): void => {
  listeners.forEach((listener) => listener());
};

const setState = (patch: Partial<DiagnosticsState>): void => {
  state = { ...state, ...patch };
  emit();
};

const truncate = (value: string, max = MAX_DETAIL_CHARS): string =>
  value.length > max ? `${value.slice(0, max)}...` : value;

export const getDiagnosticsState = (): DiagnosticsState => state;

export const subscribeDiagnostics = (listener: Listener): (() => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const useDiagnosticsState = (): DiagnosticsState =>
  useSyncExternalStore(
    subscribeDiagnostics,
    getDiagnosticsState,
    getDiagnosticsState,
  );

export const recordDiagnosticFailure = (input: {
  kind: DiagnosticFailureKind;
  code?: string;
  message?: string;
}): DiagnosticFailure => {
  const code = truncate(redactSensitiveText(input.code?.trim() ?? ''), 80);
  const message = truncate(redactSensitiveText(input.message?.trim() ?? ''));
  const failure: DiagnosticFailure = {
    id: `${Date.now()}-${++failureSeq}`,
    atIso: new Date().toISOString(),
    kind: input.kind,
    code:
      code ||
      (input.kind === 'stream'
        ? 'stream-failed'
        : input.kind === 'service'
          ? 'service-failed'
          : 'playback-failed'),
    message: message || code || 'Playback failed',
  };
  setState({
    failures: [failure, ...state.failures].slice(0, MAX_FAILURES),
  });
  return failure;
};

export const clearDiagnosticFailures = (): void => {
  if (state.failures.length === 0) {
    return;
  }
  setState({ failures: [] });
};

export const formatDiagnosticsForExport = (): string[] => {
  const lines: string[] = [];
  if (state.failures.length === 0) {
    return lines;
  }
  lines.push('# Recent playback and stream failures:');
  for (const failure of state.failures) {
    lines.push(
      `# [${failure.atIso}] ${failure.kind} ${redactSensitiveText(failure.code)}: ${redactSensitiveText(failure.message)}`,
    );
  }
  return lines;
};

export const resetDiagnosticsForTesting = (): void => {
  state = INITIAL_STATE;
  failureSeq = 0;
  emit();
};
