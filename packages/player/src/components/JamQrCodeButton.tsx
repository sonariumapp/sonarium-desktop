import { invoke } from '@tauri-apps/api/core';
import { QrCode } from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { FC } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';
import { Button, Popover, Tooltip } from '@nuclearplayer/ui';

import { useCoreSetting } from '../hooks/useCoreSetting';
import { InfoField } from '../views/Settings/InfoField';

const LOGO_SIZE = 40;
const LOGO_URL = '/logo-icon-on-white.png';

export const JamQrCodeButton: FC = () => {
  const { t } = useTranslation('remote');
  const [jamEnabled] = useCoreSetting<boolean>('integrations.jam.enabled');
  const [remoteUrl] = useCoreSetting<string>('integrations.jam.remoteUrl');

  if (!jamEnabled || !remoteUrl) {
    return null;
  }

  let pairingCode: string | null;
  try {
    pairingCode = new URL(remoteUrl).searchParams.get('pair');
  } catch {
    pairingCode = null;
  }

  const revokeDevices = async () => {
    try {
      await invoke('http_api_clear_tokens');
      toast.success(t('qrCode.revoked'));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <Tooltip content={t('qrCode.tooltip')} side="bottom">
      <Popover
        trigger={<QrCode size={20} />}
        anchor="bottom"
        className="relative"
        panelClassName="flex max-w-80 w-80 flex-col items-center gap-2 p-4"
      >
        <QRCodeSVG
          className="text-primary rounded-lg"
          value={remoteUrl ?? ''}
          size={200}
          fgColor="currentColor"
          bgColor="#ffffff"
          marginSize={2}
          imageSettings={{
            src: LOGO_URL,
            height: LOGO_SIZE,
            width: LOGO_SIZE,
            excavate: true,
          }}
        />
        {pairingCode && (
          <InfoField label={t('qrCode.pairingCode')} value={pairingCode} />
        )}
        <InfoField label={t('qrCode.instructions')} value={remoteUrl} />
        <p className="border-accent-orange/40 bg-accent-orange/10 text-accent-orange rounded-md border-2 px-2 py-1.5 text-[11px] leading-snug">
          {t('qrCode.warning')}
        </p>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void revokeDevices()}
        >
          {t('qrCode.revokeDevices')}
        </Button>
      </Popover>
    </Tooltip>
  );
};
