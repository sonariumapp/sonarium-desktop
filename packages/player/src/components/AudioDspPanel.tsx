import {
  Activity,
  Cpu,
  Gauge,
  Radio,
  RotateCcw,
  Sliders,
  Sparkles,
  Volume2,
} from 'lucide-react';
import { useEffect, useState, type FC } from 'react';
import { toast } from 'sonner';

import { useTranslation } from '@nuclearplayer/i18n';

import { useCoreSetting } from '../hooks/useCoreSetting';
import { haptic } from '../services/androidMediaBridge';
import { isTauriRuntime, useKaraokeAiStore } from '../services/karaokeAi';
import {
  BIT_PERFECT_SETTING_KEY,
  EQ_LABELS,
  EQ_PRESETS,
  isAiInstrumentalUrl,
  PREAMP_MAX_DB,
  PREAMP_MIN_DB,
  PREAMP_SETTING_KEY,
  REPLAY_GAIN_SETTING_KEY,
  setPreampDb,
  syncAudioElementDsp,
  useMobileEnhancementsStore,
  wasOutputClipping,
} from '../services/mobileEnhancements';
import type { AmbientSpace } from '../services/soundSpaces';
import { useQueueStore } from '../stores/queue/queueStore';
import { useSettingsStore } from '../stores/settingsStore';
import { useSoundStore } from '../stores/soundStore';
import { isAndroidRuntime } from '../utils/runtime';
import { nativePlaybackAvailable } from './NativeSound';

const DSP_RANGE_CLS =
  'surface-input border-border h-2 cursor-pointer appearance-none rounded-full border [&::-webkit-slider-thumb]:h-4 [&::-webkit-slider-thumb]:w-4 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border-2 [&::-webkit-slider-thumb]:border-background [&::-webkit-slider-thumb]:bg-foreground [&::-webkit-slider-thumb]:shadow-sm [&::-moz-range-thumb]:h-4 [&::-moz-range-thumb]:w-4 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-2 [&::-moz-range-thumb]:border-background [&::-moz-range-thumb]:bg-foreground';

const dspOptionBtnCls = (active: boolean): string =>
  active
    ? 'border border-foreground bg-foreground text-background shadow-sm'
    : 'surface-input border border-border opacity-85 hover:opacity-100';

type AudioOutputInfo = {
  deviceName?: string;
  deviceType?: string;
  isUsbDac?: boolean;
  sampleRate?: number;
  framesPerBuffer?: number;
  supportedSampleRates?: string;
  error?: string;
};

type DspSectionTab = 'tone' | 'engine' | 'effects';

const readAudioOutputInfo = (): AudioOutputInfo | null => {
  try {
    const raw = window.NuclearAndroid?.getAudioOutputInfo?.();
    return raw ? (JSON.parse(raw) as AudioOutputInfo) : null;
  } catch {
    return null;
  }
};

// Post-limiter clip indicator: polls output tap when DSP graph is active.
const ClipLight: FC = () => {
  const { t } = useTranslation('dsp');
  const [clipping, setClipping] = useState(false);

  useEffect(() => {
    const id = window.setInterval(() => {
      setClipping(wasOutputClipping());
    }, 250);
    return () => window.clearInterval(id);
  }, []);

  return (
    <span className="inline-flex items-center gap-1.5 text-[11px] font-semibold">
      <span
        role="img"
        aria-label={t('clipLight')}
        title={t('clipLightTitle')}
        data-clipped={clipping || undefined}
        className={`inline-block size-2.5 shrink-0 rounded-full border transition-colors ${
          clipping
            ? 'border-accent-red bg-accent-red shadow-[0_0_8px_rgba(239,68,68,0.85)]'
            : 'border-foreground/30 bg-transparent'
        }`}
      />
      <span className={clipping ? 'text-accent-red font-bold' : 'opacity-65'}>
        {clipping ? 'CLIP' : 'OK'}
      </span>
    </span>
  );
};

type AudioDspPanelProps = {
  showMobileOnlyControls?: boolean;
};

export const AudioDspPanel: FC<AudioDspPanelProps> = ({
  showMobileOnlyControls = false,
}) => {
  const { t } = useTranslation('dsp');
  const [activeTab, setActiveTab] = useState<DspSectionTab>('tone');
  const [outputInfo, setOutputInfo] = useState<AudioOutputInfo | null>(null);

  const [autoDownloadPlayed, setAutoDownloadPlayed] = useCoreSetting<boolean>(
    'playback.autoDownloadPlayed',
  );
  const [nativeAudio, setNativeAudio] = useCoreSetting<boolean>(
    'playback.nativeAudio',
  );

  const storedPreampDb = useSettingsStore(
    (state) => state.values[PREAMP_SETTING_KEY],
  );
  const preampDb = typeof storedPreampDb === 'number' ? storedPreampDb : 0;
  const replayGainMode = useSettingsStore(
    (state) => state.values[REPLAY_GAIN_SETTING_KEY],
  );
  const bitPerfect = useSettingsStore(
    (state) => state.values[BIT_PERFECT_SETTING_KEY] === true,
  );
  const setSettingValue = useSettingsStore((state) => state.setValue);

  const {
    sponsorBlockEnabled,
    preResolveEnabled,
    playbackSpeed,
    preservePitch,
    bassBoostDb,
    loudnessBoostDb,
    eqBands,
    ambientSpace,
    ambientVolume,
    spatial8dEnabled,
    shakeToSkipEnabled,
    shakeSensitivity,
    visualizerEnabled,
    karaokeEnabled,
    crossfadeSeconds,
    silenceTrimEnabled,
    endlessRadioEnabled,
    setSponsorBlockEnabled,
    setPreResolveEnabled,
    setPlaybackSpeed,
    setPreservePitch,
    setBassBoostDb,
    setLoudnessBoostDb,
    setEqBand,
    applyEqPreset,
    resetDsp,
    setAmbientSpace,
    setAmbientVolume,
    setSpatial8dEnabled,
    setShakeToSkipEnabled,
    setShakeSensitivity,
    setVisualizerEnabled,
    setKaraokeEnabled,
    karaokeMode,
    karaokeAiModel,
    setKaraokeMode,
    setKaraokeAiModel,
    setCrossfadeSeconds,
    setSilenceTrimEnabled,
    setEndlessRadioEnabled,
  } = useMobileEnhancementsStore();

  const currentItem = useQueueStore((state) => state.getCurrentItem());
  const srcUrl = useSoundStore((s) => s.src?.url);
  const {
    stage: aiStage,
    percent: aiPercent,
    message: aiMessage,
    status: aiStatus,
    clearCache: clearAiCache,
  } = useKaraokeAiStore();
  const isAiActive = karaokeEnabled && isAiInstrumentalUrl(srcUrl);
  const isAiBusy =
    aiStage === 'downloading_runtime' ||
    aiStage === 'downloading_model' ||
    aiStage === 'decoding' ||
    aiStage === 'separating' ||
    aiStage === 'writing';

  useEffect(() => {
    setOutputInfo(readAudioOutputInfo());
  }, []);

  const stream = currentItem?.track.streamCandidates?.[0]?.stream;
  const localFile = currentItem?.track.localFile;
  const localFormat = localFile?.format === 'MPEG' ? 'MP3' : localFile?.format;
  const sourceLabel = stream
    ? [stream.codec, stream.container].filter(Boolean).join(' / ') ||
      stream.protocol
    : (localFormat ?? 'Not resolved');
  const bitrateKbps = stream?.bitrateKbps ?? localFile?.bitrateKbps;
  const isLossless = Boolean(
    (stream?.codec && /flac|alac|wav|pcm/i.test(stream.codec)) ||
      (localFormat && /flac|alac|wav|aiff/i.test(localFormat)),
  );
  const gain = currentItem?.track.replayGain;
  const gainMode = typeof replayGainMode === 'string' ? replayGainMode : 'off';
  const gainDb =
    gainMode === 'album'
      ? (gain?.albumGainDb ?? gain?.trackGainDb)
      : gain?.trackGainDb;

  const isAndroid = isAndroidRuntime();
  const nativeCapable = isAndroid && nativePlaybackAvailable();
  const nativeEngineActive = nativeCapable && nativeAudio !== false;

  const dspEffectsActive =
    !bitPerfect &&
    (preampDb !== 0 ||
      bassBoostDb > 0 ||
      loudnessBoostDb > 0 ||
      spatial8dEnabled ||
      karaokeEnabled ||
      eqBands.some((g) => Math.abs(g) > 0.1));

  return (
    <div className="space-y-3.5">
      {/* Header + Reset */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-sm font-extrabold tracking-tight">
          <Sliders size={16} className="text-primary" /> Audio DSP &amp; Output
          Engine
          <ClipLight />
        </span>
        <button
          type="button"
          className="surface-input border-border flex min-h-[36px] items-center gap-1.5 rounded-lg border px-2.5 text-xs font-bold transition active:scale-95"
          onClick={() => {
            haptic('light');
            resetDsp();
            toast.info('Audio DSP reset to flat');
          }}
        >
          <RotateCcw size={13} /> Reset DSP
        </button>
      </div>

      {/* Signal & Output Status Banner */}
      <div className="surface-card border-border/80 space-y-2 rounded-xl border p-3">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="surface-input border-border text-foreground inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-bold">
              <span
                className={`h-2 w-2 rounded-full ${
                  nativeEngineActive
                    ? 'bg-emerald-400'
                    : bitPerfect
                      ? 'bg-amber-400'
                      : dspEffectsActive
                        ? 'bg-sky-400'
                        : 'bg-foreground/50'
                }`}
              />
              <Cpu size={11} />
              {nativeEngineActive
                ? 'Media3 Native'
                : bitPerfect
                  ? 'Bit-Perfect Bypass'
                  : dspEffectsActive
                    ? 'WebAudio DSP Active'
                    : 'WebAudio Standard'}
            </span>
            {isLossless && (
              <span className="surface-input text-foreground inline-flex items-center gap-1 rounded-full border border-cyan-500/50 px-2 py-0.5 text-[10px] font-extrabold tracking-wide uppercase">
                <span className="h-1.5 w-1.5 rounded-full bg-cyan-400" />
                Lossless
              </span>
            )}
            <span className="surface-input border-border text-foreground rounded-full border px-2 py-0.5 font-mono text-[11px] opacity-90">
              {sourceLabel}
              {bitrateKbps ? ` · ${bitrateKbps} kbps` : ''}
            </span>
          </div>
          {outputInfo && !outputInfo.error && (
            <span className="flex items-center gap-1 font-mono text-[11px] opacity-80">
              <Volume2 size={12} />
              {outputInfo.deviceName ?? 'System output'}
              {outputInfo.isUsbDac ? ' (USB DAC)' : ''}
              {typeof outputInfo.sampleRate === 'number' &&
              outputInfo.sampleRate > 0
                ? ` · ${Math.round(outputInfo.sampleRate / 1000)} kHz`
                : ''}
            </span>
          )}
        </div>
      </div>

      {/* Clean 3-Tab Segmented Switcher */}
      <div
        role="tablist"
        aria-label="DSP sections"
        className="surface-input border-border grid grid-cols-3 gap-1 rounded-xl border p-1 text-xs font-bold"
      >
        {(
          [
            ['tone', 'Tone & EQ'],
            ['engine', 'Engine & Fidelity'],
            ['effects', 'Effects & Studio'],
          ] as Array<[DspSectionTab, string]>
        ).map(([tabKey, label]) => (
          <button
            key={tabKey}
            type="button"
            role="tab"
            aria-selected={activeTab === tabKey}
            onClick={() => {
              haptic('light');
              setActiveTab(tabKey);
            }}
            className={`min-h-[38px] cursor-pointer rounded-lg px-2 py-1.5 transition-none ${
              activeTab === tabKey
                ? 'bg-primary text-primary-foreground border-foreground/25 border shadow-sm'
                : 'opacity-75 hover:opacity-100'
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {/* TAB 1: Tone & EQ */}
      {activeTab === 'tone' && (
        <div className="space-y-3">
          {nativeEngineActive && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-amber-500/40 bg-amber-500/10 p-3 text-xs">
              <span className="leading-snug opacity-90">
                Android Media3 Native Engine is active for hardware decoding.
                Switch to WebAudio DSP to hear real-time EQ, Preamp &amp; Bass
                Boost.
              </span>
              <button
                type="button"
                onClick={() => {
                  haptic('medium');
                  void setNativeAudio(false);
                  toast.info('Switched to WebAudio DSP engine');
                }}
                className="bg-primary text-primary-foreground min-h-[34px] shrink-0 cursor-pointer rounded-lg px-3 text-xs font-bold"
              >
                Use WebAudio DSP
              </button>
            </div>
          )}

          {/* 1-Tap Mood Mixes */}
          <div className="surface-card border-border/80 rounded-xl border p-3">
            <div className="mb-2 text-xs font-bold">1-Tap Mood Mixes</div>
            <div className="grid grid-cols-2 gap-1.5 text-xs font-bold">
              <button
                type="button"
                onClick={() => {
                  haptic('medium');
                  setPlaybackSpeed(0.85);
                  setPreservePitch(false);
                  setAmbientSpace('rain');
                  setAmbientVolume(0.35);
                  setBassBoostDb(3);
                  toast.info('Late Night Chill activated');
                }}
                className="surface-input border-border cursor-pointer rounded-lg border px-2.5 py-2 text-left transition active:scale-95"
              >
                Late Night Chill
                <div className="text-[10px] font-normal opacity-70">
                  Slowed + Rain + Warm Bass
                </div>
              </button>
              <button
                type="button"
                onClick={() => {
                  haptic('medium');
                  setPlaybackSpeed(1.0);
                  setPreservePitch(true);
                  setAmbientSpace('off');
                  setBassBoostDb(8);
                  setLoudnessBoostDb(4);
                  applyEqPreset('Bass Boost');
                  toast.info('Gym Hype activated');
                }}
                className="surface-input border-border cursor-pointer rounded-lg border px-2.5 py-2 text-left transition active:scale-95"
              >
                Gym Hype
                <div className="text-[10px] font-normal opacity-70">
                  Max Bass + Loudness Punch
                </div>
              </button>
              <button
                type="button"
                onClick={() => {
                  haptic('medium');
                  setPlaybackSpeed(1.0);
                  setPreservePitch(true);
                  setAmbientSpace('vinyl');
                  setAmbientVolume(0.3);
                  setBassBoostDb(2);
                  applyEqPreset('Acoustic');
                  toast.info('Vinyl Study activated');
                }}
                className="surface-input border-border cursor-pointer rounded-lg border px-2.5 py-2 text-left transition active:scale-95"
              >
                Vinyl Study
                <div className="text-[10px] font-normal opacity-70">
                  Vinyl Crackle + Cozy Acoustic
                </div>
              </button>
              <button
                type="button"
                onClick={() => {
                  haptic('light');
                  resetDsp();
                  toast.info('Reset to Normal Studio sound');
                }}
                className="surface-input border-border cursor-pointer rounded-lg border px-2.5 py-2 text-left transition active:scale-95"
              >
                Normal Studio
                <div className="text-[10px] font-normal opacity-70">
                  Clean flat playback
                </div>
              </button>
            </div>
          </div>

          {/* Preamp */}
          <div className="surface-card border-border/80 rounded-xl border p-3">
            <div className="flex items-center justify-between text-xs font-bold">
              <span>{t('preamp')}</span>
              <span className="font-mono">
                {preampDb > 0 ? `+${preampDb}` : preampDb} dB
              </span>
            </div>
            <input
              type="range"
              min={PREAMP_MIN_DB}
              max={PREAMP_MAX_DB}
              step={1}
              value={preampDb}
              aria-label={t('preamp')}
              onChange={(e) => void setPreampDb(Number(e.target.value))}
              className={`${DSP_RANGE_CLS} mt-2.5 mb-1 w-full`}
            />
          </div>

          {/* EQ Presets */}
          <div className="flex flex-wrap gap-1.5">
            {Object.keys(EQ_PRESETS).map((presetName) => (
              <button
                key={presetName}
                type="button"
                className="surface-input border-border min-h-[38px] cursor-pointer rounded-full border px-3 text-xs font-bold transition active:scale-95"
                onClick={() => {
                  haptic('light');
                  applyEqPreset(presetName);
                }}
              >
                {presetName}
              </button>
            ))}
          </div>

          {/* 5-Band Multi-Band Equalizer */}
          <div className="surface-card border-border/80 rounded-xl border p-3">
            <div className="mb-2 text-xs font-bold">
              5-Band Equalizer (-12 dB to +12 dB)
            </div>
            <div className="space-y-2">
              {EQ_LABELS.map((label, idx) => (
                <div key={label} className="flex items-center gap-2 text-xs">
                  <span className="w-12 font-mono">{label}</span>
                  <input
                    type="range"
                    min={-12}
                    max={12}
                    step={1}
                    value={eqBands[idx]}
                    onChange={(e) => setEqBand(idx, Number(e.target.value))}
                    className={`${DSP_RANGE_CLS} flex-1`}
                  />
                  <span className="w-11 text-right font-mono">
                    {eqBands[idx] > 0 ? `+${eqBands[idx]}` : eqBands[idx]} dB
                  </span>
                </div>
              ))}
            </div>
          </div>

          {/* Bass Boost & Loudness Enhancer */}
          <div className="grid grid-cols-2 gap-2.5">
            <div className="surface-card border-border/80 rounded-xl border p-3">
              <div className="mb-1 flex justify-between text-xs font-bold">
                <span>Bass Boost</span>
                <span className="font-mono">+{bassBoostDb} dB</span>
              </div>
              <input
                type="range"
                min={0}
                max={12}
                step={1}
                value={bassBoostDb}
                onChange={(e) => setBassBoostDb(Number(e.target.value))}
                className={`${DSP_RANGE_CLS} mt-1.5 w-full`}
              />
            </div>
            <div className="surface-card border-border/80 rounded-xl border p-3">
              <div className="mb-1 flex justify-between text-xs font-bold">
                <span>Loudness</span>
                <span className="font-mono">+{loudnessBoostDb} dB</span>
              </div>
              <input
                type="range"
                min={0}
                max={12}
                step={1}
                value={loudnessBoostDb}
                onChange={(e) => setLoudnessBoostDb(Number(e.target.value))}
                className={`${DSP_RANGE_CLS} mt-1.5 w-full`}
              />
            </div>
          </div>
        </div>
      )}

      {/* TAB 2: Engine & Fidelity */}
      {activeTab === 'engine' && (
        <div className="space-y-3">
          <div className="surface-card border-border/80 grid gap-2 rounded-xl border p-3 text-xs">
            {isAndroid && (
              <label className="flex min-h-[42px] cursor-pointer items-center justify-between gap-3 font-bold">
                <div>
                  <div>Native Audio Engine (Media3 ExoPlayer)</div>
                  <div className="text-[11px] font-normal opacity-70">
                    Hardware ExoPlayer pipeline with native USB DAC &amp; HLS
                    gapless focus
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={nativeAudio !== false}
                  onChange={(e) => {
                    haptic('light');
                    void setNativeAudio(e.target.checked);
                  }}
                />
              </label>
            )}

            <label className="flex min-h-[42px] items-center justify-between gap-3 font-bold">
              <span>ReplayGain</span>
              <select
                className="surface-input border-border h-9 rounded-md border px-2.5 py-1.5 font-mono text-[11px] leading-normal"
                value={typeof replayGainMode === 'string' ? replayGainMode : 'off'}
                onChange={(e) => {
                  void setSettingValue(REPLAY_GAIN_SETTING_KEY, e.target.value);
                  syncAudioElementDsp();
                }}
              >
                <option value="off">Off</option>
                <option value="track">Track gain</option>
                <option value="album">Album gain</option>
              </select>
            </label>

            <label className="flex min-h-[42px] cursor-pointer items-center justify-between gap-3 font-bold">
              <div>
                <div>DSP Bypass / External EQ</div>
                <div className="text-[11px] font-normal opacity-70">
                  Leave internal DSP neutral for an external DAC or Wavelet
                </div>
              </div>
              <input
                type="checkbox"
                checked={bitPerfect}
                onChange={(e) => {
                  haptic('light');
                  void setSettingValue(BIT_PERFECT_SETTING_KEY, e.target.checked);
                  syncAudioElementDsp();
                }}
              />
            </label>
          </div>

          {/* Signal Path & Diagnostics */}
          <div className="surface-card border-border/80 rounded-xl border p-3 text-xs">
            <div className="mb-2 flex items-center gap-1.5 font-bold">
              <Activity size={14} className="opacity-85" /> Playback Signal
              Diagnostics
            </div>
            <dl className="space-y-1.5 font-mono text-[11px]">
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">Source</dt>
                <dd className="truncate text-right">{sourceLabel}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">Bitrate</dt>
                <dd>{bitrateKbps ? `${bitrateKbps} kbps` : 'Unknown'}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">Output device</dt>
                <dd className="truncate text-right">
                  {outputInfo?.deviceName ?? 'System output'}
                  {outputInfo?.isUsbDac ? ' (USB DAC)' : ''}
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">Device rate</dt>
                <dd>
                  {outputInfo?.sampleRate
                    ? `${Math.round(outputInfo.sampleRate / 1000)} kHz`
                    : 'Default'}
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">ReplayGain</dt>
                <dd>
                  {gainDb != null && gainMode !== 'off'
                    ? `${gainMode} ${gainDb > 0 ? '+' : ''}${gainDb.toFixed(1)} dB`
                    : 'No tag'}
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="opacity-60">DSP Graph</dt>
                <dd>
                  {bitPerfect
                    ? 'Bypassed'
                    : dspEffectsActive
                      ? 'Active (32-bit float + safety limiter)'
                      : 'Pass-through'}
                </dd>
              </div>
            </dl>
          </div>

          {/* Smart Queue & Caching Engine */}
          <div className="surface-card border-border/80 space-y-2.5 rounded-xl border p-3 text-xs font-semibold">
            <div className="flex items-center gap-1.5 font-bold">
              <Sparkles size={14} className="opacity-85" /> Smart Stream Engine
            </div>
            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span>Pre-Resolve Next 2 Queue Tracks</span>
              <input
                type="checkbox"
                checked={preResolveEnabled}
                onChange={(e) => setPreResolveEnabled(e.target.checked)}
              />
            </label>
            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span>SponsorBlock Auto-Skip (Intros/Outros)</span>
              <input
                type="checkbox"
                checked={sponsorBlockEnabled}
                onChange={(e) => setSponsorBlockEnabled(e.target.checked)}
              />
            </label>
            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span>Auto-download played songs (off by default)</span>
              <input
                type="checkbox"
                checked={Boolean(autoDownloadPlayed)}
                onChange={(e) => {
                  haptic('light');
                  void setAutoDownloadPlayed(e.target.checked);
                }}
              />
            </label>
          </div>
        </div>
      )}

      {/* TAB 3: Effects & Studio */}
      {activeTab === 'effects' && (
        <div className="space-y-3">
          {/* Speed & Pitch */}
          <div className="surface-card border-border/80 rounded-xl border p-3">
            <div className="mb-2 flex items-center justify-between text-xs font-bold">
              <span className="flex items-center gap-1">
                <Gauge size={14} /> Speed &amp; Pitch ({playbackSpeed}x)
              </span>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={preservePitch}
                  onChange={(e) => setPreservePitch(e.target.checked)}
                />
                <span>Preserve Pitch</span>
              </label>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {[
                [0.75, '0.75x'],
                [0.85, '0.85x (Slowed)'],
                [1.0, '1.0x (Normal)'],
                [1.15, '1.15x (Nightcore)'],
                [1.25, '1.25x'],
                [1.5, '1.5x'],
              ].map(([spd, lbl]) => (
                <button
                  key={String(spd)}
                  type="button"
                  onClick={() => setPlaybackSpeed(Number(spd))}
                  className={`cursor-pointer rounded-lg px-2.5 py-1.5 text-xs font-bold transition-none ${dspOptionBtnCls(
                    playbackSpeed === spd,
                  )}`}
                >
                  {lbl}
                </button>
              ))}
            </div>
          </div>

          {/* Sound Spaces & 8D Spatial Pan */}
          <div className="surface-card border-border/80 space-y-2.5 rounded-xl border p-3">
            <div className="flex items-center justify-between text-xs font-bold">
              <span>Sound Spaces &amp; 8D Spatial Pan</span>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={spatial8dEnabled}
                  onChange={(e) => {
                    haptic('light');
                    setSpatial8dEnabled(e.target.checked);
                  }}
                />
                <span>8D Pan</span>
              </label>
            </div>
            <div className="grid grid-cols-4 gap-1.5 text-xs font-bold">
              {(
                [
                  ['off', 'Off'],
                  ['rain', 'Rain'],
                  ['vinyl', 'Vinyl'],
                  ['fireplace', 'Fire'],
                ] as Array<[AmbientSpace, string]>
              ).map(([mode, label]) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => {
                    haptic('light');
                    setAmbientSpace(mode);
                  }}
                  className={`cursor-pointer rounded-lg py-2 transition-none active:scale-95 ${dspOptionBtnCls(
                    ambientSpace === mode,
                  )}`}
                >
                  {label}
                </button>
              ))}
            </div>
            {ambientSpace !== 'off' && (
              <div className="flex items-center gap-2 text-xs">
                <span className="opacity-75">Ambience</span>
                <input
                  type="range"
                  min={0.05}
                  max={1}
                  step={0.05}
                  value={ambientVolume}
                  onChange={(e) => setAmbientVolume(Number(e.target.value))}
                  className={`${DSP_RANGE_CLS} flex-1`}
                />
                <span className="w-9 text-right font-mono">
                  {Math.round(ambientVolume * 100)}%
                </span>
              </div>
            )}
          </div>

          {/* AI Karaoke & Transition Effects */}
          <div className="surface-card border-border/80 space-y-2.5 rounded-xl border p-3 text-xs font-semibold">
            <div className="space-y-2">
              <label className="flex cursor-pointer items-center justify-between font-bold">
                <span>Karaoke Vocal Remover</span>
                <input
                  type="checkbox"
                  checked={karaokeEnabled}
                  onChange={(e) => {
                    haptic('light');
                    setKaraokeEnabled(e.target.checked);
                  }}
                />
              </label>
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="opacity-75">Engine:</span>
                <div className="flex gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      haptic('light');
                      setKaraokeMode('ai');
                    }}
                    className={`cursor-pointer rounded px-2 py-1 font-bold ${dspOptionBtnCls(
                      karaokeMode === 'ai',
                    )}`}
                  >
                    AI Studio
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      haptic('light');
                      setKaraokeMode('realtime');
                    }}
                    className={`cursor-pointer rounded px-2 py-1 font-bold ${dspOptionBtnCls(
                      karaokeMode === 'realtime',
                    )}`}
                  >
                    Instant DSP
                  </button>
                </div>
              </div>
              {karaokeMode === 'ai' && (
                <div className="border-border/60 space-y-1.5 border-t pt-1.5 text-[11px]">
                  {!isTauriRuntime() ? (
                    <div className="opacity-70">
                      AI Studio separation requires the native app — Instant
                      LR4 DSP is active.
                    </div>
                  ) : (
                    <>
                      <div className="flex items-center justify-between gap-2">
                        <span className="opacity-75">AI Model:</span>
                        <div className="flex gap-1">
                          <button
                            type="button"
                            onClick={() => {
                              haptic('light');
                              setKaraokeAiModel('hq');
                            }}
                            className={`cursor-pointer rounded px-2 py-0.5 font-bold ${dspOptionBtnCls(
                              karaokeAiModel === 'hq',
                            )}`}
                          >
                            HQ (~67 MB)
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              haptic('light');
                              setKaraokeAiModel('fast');
                            }}
                            className={`cursor-pointer rounded px-2 py-0.5 font-bold ${dspOptionBtnCls(
                              karaokeAiModel === 'fast',
                            )}`}
                          >
                            Fast (~53 MB)
                          </button>
                        </div>
                      </div>
                      {isAiBusy && (
                        <div className="space-y-1">
                          <div className="flex justify-between text-[10px] opacity-85">
                            <span className="truncate pr-2">
                              {aiMessage || 'Preparing AI Studio...'}
                            </span>
                            <span className="font-mono">{aiPercent}%</span>
                          </div>
                          <div className="surface-input h-1.5 w-full overflow-hidden rounded-full">
                            <div
                              className="bg-primary h-full transition-all"
                              style={{ width: `${Math.max(4, aiPercent)}%` }}
                            />
                          </div>
                        </div>
                      )}
                      <div className="flex items-center justify-between gap-2 text-[10px] opacity-75">
                        <span>
                          {isAiActive
                            ? 'Studio instrumental active'
                            : karaokeEnabled
                              ? aiStage === 'error'
                                ? 'Using Instant LR4 DSP fallback'
                                : 'Instant LR4 DSP active until AI finishes'
                              : aiStatus?.runtimeInstalled
                                ? 'AI engine ready on demand'
                                : 'First use downloads ORT (~15 MB) + model'}
                        </span>
                        {aiStatus && aiStatus.cacheCount > 0 && (
                          <button
                            type="button"
                            onClick={() => {
                              void clearAiCache().then((bytes) => {
                                toast.info(
                                  `Cleared ${(bytes / (1024 * 1024)).toFixed(1)} MB of AI Karaoke cache`,
                                );
                              });
                            }}
                            className="surface-input border-border shrink-0 cursor-pointer rounded border px-2 py-0.5 font-semibold"
                          >
                            Clear Cache ({aiStatus.cacheCount} ·{' '}
                            {(aiStatus.cacheBytes / (1024 * 1024)).toFixed(0)}{' '}
                            MB)
                          </button>
                        )}
                      </div>
                    </>
                  )}
                </div>
              )}
            </div>

            <div className="border-border/50 flex items-center justify-between border-t pt-2">
              <span>DJ Auto-Crossfade</span>
              <div className="flex gap-1 text-[11px]">
                {[0, 3, 5, 8].map((sec) => (
                  <button
                    key={sec}
                    type="button"
                    onClick={() => {
                      haptic('light');
                      setCrossfadeSeconds(sec);
                    }}
                    className={`cursor-pointer rounded px-2 py-1 font-bold ${dspOptionBtnCls(
                      crossfadeSeconds === sec,
                    )}`}
                  >
                    {sec === 0 ? 'Off' : `${sec}s`}
                  </button>
                ))}
              </div>
            </div>

            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span>Live Beat Visualizer in Now Playing</span>
              <input
                type="checkbox"
                checked={visualizerEnabled}
                onChange={(e) => {
                  haptic('light');
                  setVisualizerEnabled(e.target.checked);
                }}
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span>Silence Trimmer (Skip Silent Intros/Outros)</span>
              <input
                type="checkbox"
                checked={silenceTrimEnabled}
                onChange={(e) => {
                  haptic('light');
                  setSilenceTrimEnabled(e.target.checked);
                }}
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between gap-2">
              <span className="flex items-center gap-1.5">
                <Radio size={13} /> Endless Vibe Radio (Auto-Queue Similar)
              </span>
              <input
                type="checkbox"
                checked={endlessRadioEnabled}
                onChange={(e) => {
                  haptic('light');
                  setEndlessRadioEnabled(e.target.checked);
                }}
              />
            </label>

            {showMobileOnlyControls && (
              <>
                <label className="flex cursor-pointer items-center justify-between gap-2">
                  <span>Shake Phone to Skip Track</span>
                  <input
                    type="checkbox"
                    checked={shakeToSkipEnabled}
                    onChange={(e) => {
                      haptic('light');
                      setShakeToSkipEnabled(e.target.checked);
                    }}
                  />
                </label>
                {shakeToSkipEnabled && (
                  <div className="flex items-center justify-between pl-2 text-[11px]">
                    <span className="opacity-75">Shake sensitivity:</span>
                    <div className="flex gap-1">
                      {(['low', 'medium', 'high'] as const).map((level) => (
                        <button
                          key={level}
                          type="button"
                          onClick={() => {
                            haptic('light');
                            setShakeSensitivity(level);
                          }}
                          className={`cursor-pointer rounded px-2 py-0.5 font-bold capitalize ${dspOptionBtnCls(
                            shakeSensitivity === level,
                          )}`}
                        >
                          {level}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
