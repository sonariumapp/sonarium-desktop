
use std::f32::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use serde::{Deserialize, Serialize};

pub const BAND_FREQS_HZ: [f32; 5] = [100.0, 250.0, 1000.0, 3500.0, 8000.0];
pub const BAND_LABELS: [&str; 5] = ["Bass", "Low-Mid", "Mid", "Presence", "Treble"];
pub const DSP_MIN_DB: f32 = -12.0;
pub const DSP_MAX_DB: f32 = 12.0;
pub const MAX_REPLAY_GAIN_LINEAR: f32 = 4.0;
pub const MAX_PREAMP_LINEAR: f32 = 4.0;

pub fn clamp_db(db: f32) -> f32 {
    if db.is_finite() {
        db.clamp(DSP_MIN_DB, DSP_MAX_DB)
    } else {
        0.0
    }
}

pub fn preamp_linear(db: f32) -> f32 {
    let lin = 10.0_f32.powf(clamp_db(db) / 20.0);
    if lin.is_finite() {
        lin.clamp(0.0, MAX_PREAMP_LINEAR)
    } else {
        1.0
    }
}

/// ReplayGain linear multiplier with the same 4x ceiling as the mobile path.
/// A hostile tag like +200 dB must never blow out the output stage.
pub fn replay_gain_linear(gain_db: Option<f32>, peak: Option<f32>) -> f32 {
    let Some(gain_db) = gain_db.filter(|value| value.is_finite()) else {
        return 1.0;
    };
    let linear = 10.0_f32.powf(gain_db / 20.0);
    if !linear.is_finite() || linear <= 0.0 {
        return 1.0;
    }
    let capped = linear.min(MAX_REPLAY_GAIN_LINEAR);
    match peak.filter(|value| value.is_finite() && *value > 0.0) {
        Some(peak) => capped.min(1.0 / peak),
        None => capped,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DspConfig {
    pub enabled: bool,
    pub preamp_db: f32,
    pub bands_db: [f32; 5],
    #[serde(default)]
    pub bit_perfect: bool,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands_db: [0.0; 5],
            bit_perfect: false,
        }
    }
}

impl DspConfig {
    pub fn sanitized(mut self) -> Self {
        self.preamp_db = clamp_db(self.preamp_db);
        for band in &mut self.bands_db {
            *band = clamp_db(*band);
        }
        self
    }
}

pub struct DspState {
    enabled: AtomicBool,
    bit_perfect: AtomicBool,
    preamp_tenths: AtomicI32,
    bands_tenths: [AtomicI32; 5],
    version: AtomicU64,
}

impl DspState {
    pub fn new(cfg: &DspConfig) -> Arc<Self> {
        Arc::new(Self {
            enabled: AtomicBool::new(cfg.enabled),
            bit_perfect: AtomicBool::new(cfg.bit_perfect),
            preamp_tenths: AtomicI32::new(to_tenths(cfg.preamp_db)),
            bands_tenths: [
                AtomicI32::new(to_tenths(cfg.bands_db[0])),
                AtomicI32::new(to_tenths(cfg.bands_db[1])),
                AtomicI32::new(to_tenths(cfg.bands_db[2])),
                AtomicI32::new(to_tenths(cfg.bands_db[3])),
                AtomicI32::new(to_tenths(cfg.bands_db[4])),
            ],
            version: AtomicU64::new(1),
        })
    }

    pub fn config(&self) -> DspConfig {
        DspConfig {
            enabled: self.enabled.load(Ordering::Relaxed),
            bit_perfect: self.bit_perfect.load(Ordering::Relaxed),
            preamp_db: self.preamp_tenths.load(Ordering::Relaxed) as f32 / 10.0,
            bands_db: [
                self.bands_tenths[0].load(Ordering::Relaxed) as f32 / 10.0,
                self.bands_tenths[1].load(Ordering::Relaxed) as f32 / 10.0,
                self.bands_tenths[2].load(Ordering::Relaxed) as f32 / 10.0,
                self.bands_tenths[3].load(Ordering::Relaxed) as f32 / 10.0,
                self.bands_tenths[4].load(Ordering::Relaxed) as f32 / 10.0,
            ],
        }
    }

    pub fn is_bit_perfect(&self) -> bool {
        self.bit_perfect.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn set_bit_perfect(&self, bit_perfect: bool) {
        self.bit_perfect.store(bit_perfect, Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn set_preamp_db(&self, db: f32) {
        self.preamp_tenths
            .store(to_tenths(clamp_db(db)), Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn set_band_db(&self, band: usize, db: f32) {
        if band < 5 {
            self.bands_tenths[band].store(to_tenths(clamp_db(db)), Ordering::Relaxed);
            self.version.fetch_add(1, Ordering::Release);
        }
    }

    pub fn apply_preset(&self, preamp_db: f32, bands_db: [f32; 5], enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
        self.preamp_tenths
            .store(to_tenths(clamp_db(preamp_db)), Ordering::Relaxed);
        for (i, &db) in bands_db.iter().enumerate() {
            self.bands_tenths[i].store(to_tenths(clamp_db(db)), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn apply_config(&self, cfg: &DspConfig) {
        let clean = cfg.clone().sanitized();
        self.enabled.store(clean.enabled, Ordering::Relaxed);
        self.bit_perfect.store(clean.bit_perfect, Ordering::Relaxed);
        self.preamp_tenths
            .store(to_tenths(clean.preamp_db), Ordering::Relaxed);
        for (i, &db) in clean.bands_db.iter().enumerate() {
            self.bands_tenths[i].store(to_tenths(db), Ordering::Relaxed);
        }
        self.version.fetch_add(1, Ordering::Release);
    }
}

fn to_tenths(db: f32) -> i32 {
    (clamp_db(db) * 10.0).round() as i32
}

pub fn load_dsp_config(data_dir: &Path) -> DspConfig {
    let path = data_dir.join("dsp.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<DspConfig>(&raw).ok())
        .map(DspConfig::sanitized)
        .unwrap_or_default()
}

pub fn save_dsp_config(data_dir: &Path, cfg: &DspConfig) {
    if fs::create_dir_all(data_dir).is_err() {
        return;
    }
    let path = data_dir.join("dsp.json");
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(path, json);
    }
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn low_shelf(fs: f32, freq: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= fs * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn high_shelf(fs: f32, freq: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= fs * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / 2.0 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn peaking(fs: f32, freq: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || freq >= fs * 0.48 {
            return Self::identity();
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.92 {
        x
    } else {
        x.signum() * (0.92 + 0.079 * ((ax - 0.92) / 0.08).tanh())
    }
}

pub struct DspSource<I> {
    inner: I,
    state: Arc<DspState>,
    cached_version: u64,
    enabled: bool,
    bit_perfect: bool,
    preamp_lin: f32,
    filters: [[Biquad; 5]; 2],
    channel_idx: usize,
    channels: usize,
    sample_rate: f32,
}

impl<I> DspSource<I>
where
    I: Source<Item = f32>,
{
    pub fn new(inner: I, state: Arc<DspState>) -> Self {
        let channels = usize::from(inner.channels().get()).max(1);
        let sample_rate = inner.sample_rate().get() as f32;
        let mut src = Self {
            inner,
            state,
            cached_version: 0,
            enabled: false,
            bit_perfect: false,
            preamp_lin: 1.0,
            filters: [[Biquad::identity(); 5]; 2],
            channel_idx: 0,
            channels,
            sample_rate,
        };
        src.refresh_if_needed();
        src
    }

    fn refresh_if_needed(&mut self) {
        let v = self.state.version.load(Ordering::Acquire);
        if v == self.cached_version {
            return;
        }
        self.cached_version = v;
        let cfg = self.state.config();
        self.enabled = cfg.enabled;
        self.bit_perfect = cfg.bit_perfect;
        self.preamp_lin = preamp_linear(cfg.preamp_db);
        for (i, &freq) in BAND_FREQS_HZ.iter().enumerate() {
            let f = match i {
                0 => Biquad::low_shelf(self.sample_rate, freq, cfg.bands_db[i]),
                4 => Biquad::high_shelf(self.sample_rate, freq, cfg.bands_db[i]),
                _ => Biquad::peaking(self.sample_rate, freq, 0.7, cfg.bands_db[i]),
            };
            for ch in 0..2 {
                // keep z1/z2 so it doesnt pop when draggin
                let (z1, z2) = (self.filters[ch][i].z1, self.filters[ch][i].z2);
                self.filters[ch][i] = Biquad { z1, z2, ..f };
            }
        }
    }
}

impl<I> Iterator for DspSource<I>
where
    I: Source<Item = f32>,
{
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        let ch = self.channel_idx;
        self.channel_idx = (self.channel_idx + 1) % self.channels;
        if ch == 0 {
            self.refresh_if_needed();
        }
        // Bit-perfect / DSP bypass must return the decoded PCM untouched:
        // no preamp, no biquads and no soft limiter.
        if self.bit_perfect || !self.enabled || ch >= 2 {
            return Some(sample);
        }
        let mut s = sample * self.preamp_lin;
        for biquad in &mut self.filters[ch] {
            s = biquad.process(s);
        }
        Some(soft_limit(s))
    }
}

impl<I> Source for DspSource<I>
where
    I: Source<Item = f32>,
{
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        for ch in &mut self.filters {
            for b in ch {
                b.z1 = 0.0;
                b.z2 = 0.0;
            }
        }
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SeqSource {
        samples: Vec<f32>,
        pos: usize,
        channels: u16,
        rate: u32,
    }

    impl SeqSource {
        fn mono(samples: &[f32]) -> Self {
            Self {
                samples: samples.to_vec(),
                pos: 0,
                channels: 1,
                rate: 44_100,
            }
        }
    }

    impl Iterator for SeqSource {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            let sample = *self.samples.get(self.pos)?;
            self.pos += 1;
            Some(sample)
        }
    }

    impl Source for SeqSource {
        fn current_span_len(&self) -> Option<usize> {
            Some(self.samples.len())
        }
        fn channels(&self) -> ChannelCount {
            std::num::NonZeroU16::new(self.channels).unwrap()
        }
        fn sample_rate(&self) -> SampleRate {
            std::num::NonZeroU32::new(self.rate).unwrap()
        }
        fn total_duration(&self) -> Option<Duration> {
            None
        }
    }

    #[test]
    fn soft_limiter_keeps_output_below_one() {
        assert!((soft_limit(0.5) - 0.5).abs() < 1e-6);
        assert!(soft_limit(4.0) < 1.0);
        assert!(soft_limit(-4.0) > -1.0);
    }

    #[test]
    fn dsp_state_clamps_and_roundtrips() {
        let state = DspState::new(&DspConfig::default());
        state.set_enabled(true);
        state.set_preamp_db(20.0);
        state.set_band_db(0, -18.0);
        let cfg = state.config();
        assert!(cfg.enabled);
        assert_eq!(cfg.preamp_db, 12.0);
        assert_eq!(cfg.bands_db[0], -12.0);
    }

    #[test]
    fn dsp_state_clamps_non_finite_and_hostile_values() {
        let state = DspState::new(&DspConfig {
            enabled: true,
            preamp_db: 999.0,
            bands_db: [99.0, -99.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY],
            bit_perfect: false,
        });
        state.set_preamp_db(f32::NAN);
        assert_eq!(state.config().preamp_db, 0.0);
        state.set_preamp_db(f32::INFINITY);
        assert_eq!(state.config().preamp_db, 0.0);
        state.set_preamp_db(100.0);
        assert_eq!(state.config().preamp_db, 12.0);
        state.set_band_db(0, f32::NAN);
        assert_eq!(state.config().bands_db[0], 0.0);
        state.apply_preset(100.0, [99.0, -99.0, f32::NAN, f32::INFINITY, 3.0], true);
        let cfg = state.config();
        assert_eq!(cfg.preamp_db, 12.0);
        assert_eq!(cfg.bands_db, [12.0, -12.0, 0.0, 0.0, 3.0]);
        assert!(preamp_linear(100.0) <= MAX_PREAMP_LINEAR);
        assert_eq!(preamp_linear(f32::NAN), 1.0);
    }

    #[test]
    fn replay_gain_linear_caps_hostile_tags_at_four_x() {
        assert_eq!(replay_gain_linear(Some(200.0), None), 4.0);
        assert!(replay_gain_linear(Some(12.0), None) <= MAX_REPLAY_GAIN_LINEAR);
        assert!((replay_gain_linear(Some(12.0), None) - 3.981_071_7).abs() < 1e-4);
        assert!((replay_gain_linear(Some(0.0), None) - 1.0).abs() < 1e-6);
        assert_eq!(replay_gain_linear(Some(f32::NAN), None), 1.0);
        assert_eq!(replay_gain_linear(None, None), 1.0);
        assert!((replay_gain_linear(Some(6.0), Some(0.5)) - 1.995_262).abs() < 1e-4);
        assert_eq!(replay_gain_linear(Some(200.0), Some(0.1)), 4.0_f32.min(10.0));
    }

    #[test]
    fn bit_perfect_bypasses_preamp_filters_and_limiter_exactly() {
        let input = [0.1, 0.5, 2.0, -2.0, 0.0, 0.33];
        let state = DspState::new(&DspConfig {
            enabled: true,
            preamp_db: 12.0,
            bands_db: [6.0, 4.0, -3.0, 2.0, 5.0],
            bit_perfect: true,
        });
        let out: Vec<f32> = DspSource::new(SeqSource::mono(&input), state).collect();
        assert_eq!(out, input);
    }

    #[test]
    fn disabled_dsp_returns_exact_pcm_without_injecting_samples() {
        let input = [0.1, 0.5, 2.0, -2.0, 0.0, 0.33];
        let state = DspState::new(&DspConfig {
            enabled: false,
            preamp_db: 6.0,
            bands_db: [3.0; 5],
            bit_perfect: false,
        });
        let out: Vec<f32> = DspSource::new(SeqSource::mono(&input), state).collect();
        assert_eq!(out, input);
    }

    #[test]
    fn limiter_runs_after_preamp_and_bands_when_dsp_active() {
        let state = DspState::new(&DspConfig {
            enabled: true,
            preamp_db: 12.0,
            bands_db: [0.0; 5],
            bit_perfect: false,
        });
        let out: Vec<f32> = DspSource::new(SeqSource::mono(&[0.5]), state).collect();
        assert_eq!(out.len(), 1);
        assert!(out[0] < 1.0, "limiter must sit after preamp gain");
        assert!(out[0] > 0.95);
    }

    #[test]
    fn toggling_bit_perfect_live_restores_raw_output() {
        let state = DspState::new(&DspConfig {
            enabled: true,
            preamp_db: 12.0,
            bands_db: [0.0; 5],
            bit_perfect: false,
        });
        let mut src = DspSource::new(SeqSource::mono(&[0.5, 0.5]), state.clone());
        let processed = src.next().unwrap();
        assert!(processed > 0.99 && processed < 1.0);
        state.set_bit_perfect(true);
        // version is picked up at the start of the next channel-0 frame
        let raw = src.next().unwrap();
        assert_eq!(raw, 0.5);
    }

    #[test]
    fn load_dsp_config_sanitizes_files_and_defaults_old_bit_perfect() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("dsp.json"),
            r#"{"enabled":true,"preamp_db":200.0,"bands_db":[99.0,-99.0,0.0,1.0,2.0]}"#,
        )
        .unwrap();
        let cfg = load_dsp_config(dir.path());
        assert!(cfg.enabled);
        assert!(!cfg.bit_perfect);
        assert_eq!(cfg.preamp_db, 12.0);
        assert_eq!(cfg.bands_db, [12.0, -12.0, 0.0, 1.0, 2.0]);
        fs::write(
            dir.path().join("dsp.json"),
            r#"{"enabled":true,"preamp_db":0.0,"bands_db":[0,0,0,0,0],"bit_perfect":true}"#,
        )
        .unwrap();
        assert!(load_dsp_config(dir.path()).bit_perfect);
    }

    #[test]
    fn low_shelf_boosts_bass_sine_significantly() {
        let fs = 44_100.0;
        let mut boost = Biquad::low_shelf(fs, 100.0, 12.0);
        let mut cut = Biquad::low_shelf(fs, 100.0, -12.0);
        let mut rms_in = 0.0_f32;
        let mut rms_boost = 0.0_f32;
        let mut rms_cut = 0.0_f32;
        for n in 0..4410 {
            let x = 0.1 * (2.0 * PI * 60.0 * n as f32 / fs).sin();
            let yb = boost.process(x);
            let yc = cut.process(x);
            if n >= 1000 {
                rms_in += x * x;
                rms_boost += yb * yb;
                rms_cut += yc * yc;
            }
        }
        assert!(rms_boost > rms_in * 8.0, "expected strong bass boost");
        assert!(rms_cut < rms_in * 0.2, "expected strong bass cut");
    }
}
