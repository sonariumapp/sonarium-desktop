import { useTranslation } from '@nuclearplayer/i18n';
import { Button } from '@nuclearplayer/ui';

import {
  clearDiagnosticFailures,
  useDiagnosticsState,
} from '../../services/diagnostics';

type LocalDiagnosticsPanelProps = {
  onShare: () => void | Promise<void>;
};

export const LocalDiagnosticsPanel = ({
  onShare,
}: LocalDiagnosticsPanelProps) => {
  const { t } = useTranslation('logs');
  const { failures } = useDiagnosticsState();

  return (
    <div
      className="border-border bg-muted/40 mb-4 rounded-xl border-(length:--border-width) p-3 text-xs"
      data-testid="local-diagnostics-panel"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-bold">{t('diagnostics.title')}</span>
        <Button size="sm" variant="secondary" onClick={() => void onShare()}>
          {t('shareButton')}
        </Button>
      </div>
      <p className="mt-1 opacity-70">{t('diagnostics.localOnly')}</p>

      {failures.length > 0 && (
        <div className="border-border mt-2 rounded-lg border-(length:--border-width) p-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-bold">{t('diagnostics.failuresTitle')}</span>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => clearDiagnosticFailures()}
            >
              {t('diagnostics.clearFailures')}
            </Button>
          </div>
          <ul className="mt-1 flex flex-col gap-1">
            {failures.map((failure) => (
              <li key={failure.id}>
                <div className="flex flex-wrap items-center gap-2 font-mono text-[11px] opacity-70">
                  <span>{t(`diagnostics.kind.${failure.kind}`)}</span>
                  <span>{failure.code}</span>
                  <span>{failure.atIso}</span>
                </div>
                <p className="font-mono text-[11px] break-all">
                  {failure.message}
                </p>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
};
