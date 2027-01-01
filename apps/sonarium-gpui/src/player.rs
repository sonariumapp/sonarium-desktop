//! Native audio playback for the GPUI shell using rodio (no webview/media
//! element). The output stream stays alive for the lifetime of the app while a
//! fresh `rodio::Player` is created for each loaded track.

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rodio::cpal::traits::HostTrait;
use rodio::{cpal, Decoder, DeviceSinkBuilder, DeviceTrait, MixerDeviceSink, Player};

use crate::dsp::{DspConfig, DspSource, DspState, MAX_REPLAY_GAIN_LINEAR};
use crate::library::{clamp_volume, DEFAULT_VOLUME};

pub const MIN_SPEED: f32 = 0.5;
pub const MAX_SPEED: f32 = 2.0;

pub fn clamp_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(MIN_SPEED, MAX_SPEED)
    } else {
        1.0
    }
}

pub fn clamp_replay_gain(linear: f32) -> f32 {
    if linear.is_finite() {
        linear.clamp(0.0, MAX_REPLAY_GAIN_LINEAR)
    } else {
        1.0
    }
}

pub fn preferred_audio_device(data_dir: Option<&Path>) -> Option<String> {
    let env_value = std::env::var("SONARIUM_AUDIO_DEVICE").ok();
    let file_value = data_dir
        .map(|dir| dir.join("audio-device.txt"))
        .and_then(|path| std::fs::read_to_string(path).ok());
    resolve_preferred_device(env_value.as_deref(), file_value.as_deref())
}

fn resolve_preferred_device(env_value: Option<&str>, file_value: Option<&str>) -> Option<String> {
    env_value
        .and_then(|value| {
            let trimmed = value.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .or_else(|| {
            file_value.and_then(|value| {
                let trimmed = value.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            })
        })
}

fn find_output_device(target: &str) -> Option<cpal::Device> {
    let needle = target.to_ascii_lowercase();
    let devices = cpal::default_host().output_devices().ok()?;
    for device in devices {
        let Ok(description) = device.description() else {
            continue;
        };
        let name = description.name().to_ascii_lowercase();
        let driver = description
            .driver()
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if name == needle
            || driver == needle
            || name.contains(&needle)
            || (!driver.is_empty() && driver.contains(&needle))
        {
            return Some(device);
        }
    }
    None
}

fn open_with_pipewire_node(node_id: &str) -> Result<MixerDeviceSink, String> {
    // PipeWire's ALSA plugin reads PIPEWIRE_NODE only while opening the PCM, so
    // scope the override to the open call. A numeric PipeWire node id is
    // required here; WirePlumber ignores node names in target.object.
    let previous = std::env::var_os("PIPEWIRE_NODE");
    std::env::set_var("PIPEWIRE_NODE", node_id);
    let opened = DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string());
    match previous {
        Some(value) => std::env::set_var("PIPEWIRE_NODE", value),
        None => std::env::remove_var("PIPEWIRE_NODE"),
    }
    opened
}

#[cfg(target_os = "linux")]
fn match_pipewire_sink_id(dump: &serde_json::Value, target: &str) -> Option<String> {
    let wanted = target.to_ascii_lowercase();
    for node in dump.as_array()? {
        if node.get("type").and_then(|value| value.as_str()) != Some("PipeWire:Interface:Node") {
            continue;
        }
        let Some(props) = node.pointer("/info/props") else {
            continue;
        };
        let media_class = props
            .get("media.class")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if !media_class.starts_with("Audio/Sink") {
            continue;
        }
        let name = props
            .get("node.name")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let description = props
            .get("node.description")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let matched = name.eq_ignore_ascii_case(target)
            || description.to_ascii_lowercase().contains(&wanted)
            || name.to_ascii_lowercase().contains(&wanted);
        if matched {
            if let Some(id) = node.get("id").and_then(|value| value.as_u64()) {
                return Some(id.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
enum PipewireLookup {
    Resolved(String),
    NotFound,
    Unavailable,
}

#[cfg(target_os = "linux")]
fn resolve_pipewire_sink(target: &str) -> PipewireLookup {
    if !target.is_empty() && target.chars().all(|character| character.is_ascii_digit()) {
        return PipewireLookup::Resolved(target.to_string());
    }
    let output = match std::process::Command::new("pw-dump").output() {
        Ok(output) if output.status.success() => output,
        _ => return PipewireLookup::Unavailable,
    };
    let Ok(dump) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return PipewireLookup::Unavailable;
    };
    match match_pipewire_sink_id(&dump, target) {
        Some(id) => PipewireLookup::Resolved(id),
        None => PipewireLookup::NotFound,
    }
}

fn open_output_stream(preferred: Option<&str>) -> Result<MixerDeviceSink, String> {
    if let Some(target) = preferred.map(str::trim).filter(|value| !value.is_empty()) {
        #[cfg(target_os = "linux")]
        match resolve_pipewire_sink(target) {
            PipewireLookup::Resolved(node_id) => return open_with_pipewire_node(&node_id),
            PipewireLookup::NotFound => {
                if let Some(device) = find_output_device(target) {
                    return DeviceSinkBuilder::from_device(device)
                        .map_err(|error| error.to_string())?
                        .open_sink_or_fallback()
                        .map_err(|error| error.to_string());
                }
                return Err(format!("configured output device `{target}` was not found"));
            }
            PipewireLookup::Unavailable => {
                if let Some(device) = find_output_device(target) {
                    return DeviceSinkBuilder::from_device(device)
                        .map_err(|error| error.to_string())?
                        .open_sink_or_fallback()
                        .map_err(|error| error.to_string());
                }
                return open_with_pipewire_node(target);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            if let Some(device) = find_output_device(target) {
                return DeviceSinkBuilder::from_device(device)
                    .map_err(|error| error.to_string())?
                    .open_sink_or_fallback()
                    .map_err(|error| error.to_string());
            }
            return Err(format!("configured output device `{target}` was not found"));
        }
    }
    DeviceSinkBuilder::open_default_sink()
        .map_err(|error| format!("No audio output device: {error}"))
}

pub struct AudioEngine {
    stream: Option<MixerDeviceSink>,
    preferred_device: Option<String>,
    player: Option<Player>,
    dsp: Arc<DspState>,
    volume: f32,
    replay_gain: f32,
    speed: f32,
    crossfade_secs: u8,
    fading_out: Option<(Player, Instant, Duration)>,
    fade_in_started: Option<(Instant, Duration)>,
    error: Option<String>,
}

impl AudioEngine {
    pub fn new(dsp_cfg: &DspConfig) -> Self {
        Self::new_with_device(dsp_cfg, None)
    }

    pub fn new_with_device(dsp_cfg: &DspConfig, preferred_device: Option<String>) -> Self {
        let mut engine = Self {
            stream: None,
            preferred_device,
            player: None,
            dsp: DspState::new(dsp_cfg),
            volume: DEFAULT_VOLUME,
            replay_gain: 1.0,
            speed: 1.0,
            crossfade_secs: 0,
            fading_out: None,
            fade_in_started: None,
            error: None,
        };
        engine.ensure_stream();
        engine
    }

    pub fn dsp(&self) -> &Arc<DspState> {
        &self.dsp
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = clamp_volume(volume);
        if self.fade_in_started.is_none() {
            if let Some(player) = &self.player {
                player.set_volume(self.effective_volume());
            }
        }
    }

    /// ReplayGain is applied through the player gain stage, never by mutating
    /// decoded samples. Bit-perfect mode bypasses it together with the DSP.
    pub fn set_replay_gain(&mut self, linear: f32) {
        self.replay_gain = clamp_replay_gain(linear);
        if self.fade_in_started.is_none() {
            if let Some(player) = &self.player {
                player.set_volume(self.effective_volume());
            }
        }
    }

    pub fn effective_volume(&self) -> f32 {
        let gain = if self.dsp.is_bit_perfect() {
            1.0
        } else {
            clamp_replay_gain(self.replay_gain)
        };
        clamp_volume(self.volume * gain)
    }

    #[allow(dead_code)]
    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = clamp_speed(speed);
        if let Some(player) = &self.player {
            player.set_speed(self.speed);
        }
    }

    pub fn crossfade_secs(&self) -> u8 {
        self.crossfade_secs
    }

    pub fn set_crossfade_secs(&mut self, secs: u8) {
        self.crossfade_secs = secs.clamp(0, 10);
    }

    pub fn tick_crossfade(&mut self) {
        if let Some((old, started, dur)) = &self.fading_out {
            let frac = (started.elapsed().as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
            if frac >= 1.0 {
                old.stop();
                self.fading_out = None;
            } else {
                old.set_volume(clamp_volume(self.effective_volume() * (1.0 - frac)));
            }
        }
        if let Some((started, dur)) = self.fade_in_started {
            let frac = (started.elapsed().as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
            if let Some(player) = &self.player {
                player.set_volume(clamp_volume(self.effective_volume() * frac));
            }
            if frac >= 1.0 {
                self.fade_in_started = None;
            }
        }
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn ensure_stream(&mut self) -> bool {
        if self.stream.is_some() {
            return true;
        }
        let preferred = self.preferred_device.clone();
        match open_output_stream(preferred.as_deref()) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(match preferred {
                    Some(target) if !target.trim().is_empty() => {
                        format!("Audio output device `{target}`: {error}")
                    }
                    _ => error,
                });
                false
            }
        }
    }

    /// Loads and starts a decoded local file. Returns an error string suitable
    /// for the status bar when the file or audio device cannot be opened.
    pub fn play(&mut self, path: &Path) -> Result<(), String> {
        self.play_with_replay_gain(path, 1.0)
    }

    /// Starts a local file with a ReplayGain multiplier (clamped to 4x).
    pub fn play_with_replay_gain(&mut self, path: &Path, replay_gain: f32) -> Result<(), String> {
        self.replay_gain = clamp_replay_gain(replay_gain);
        if !self.ensure_stream() {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "No audio output device".to_string()));
        }
        let file = std::fs::File::open(path)
            .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
        let decoder = Decoder::try_from(file)
            .map_err(|error| format!("cannot decode {}: {error}", path.display()))?;
        let stream = self.stream.as_ref().expect("stream ensured above");
        let player = Player::connect_new(stream.mixer());
        player.set_speed(self.speed);
        self.transition_to_player(player, DspSource::new(decoder, self.dsp.clone()));
        self.error = None;
        Ok(())
    }

    /// Loads and starts an audio stream from in-memory bytes (e.g. fetched from
    /// archive.org or a streaming provider).
    pub fn play_bytes(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.replay_gain = 1.0;
        if !self.ensure_stream() {
            return Err(self
                .error
                .clone()
                .unwrap_or_else(|| "No audio output device".to_string()));
        }
        let cursor = Cursor::new(bytes);
        let decoder = Decoder::new(cursor)
            .map_err(|error| format!("cannot decode audio stream: {error}"))?;
        let stream = self.stream.as_ref().expect("stream ensured above");
        let player = Player::connect_new(stream.mixer());
        player.set_speed(self.speed);
        self.transition_to_player(player, DspSource::new(decoder, self.dsp.clone()));
        self.error = None;
        Ok(())
    }

    fn transition_to_player<S>(&mut self, player: Player, source: S)
    where
        S: rodio::Source + Send + 'static,
    {
        if self.crossfade_secs > 0 {
            if let Some((prev_fade, _, _)) = self.fading_out.take() {
                prev_fade.stop();
            }
            if let Some(old) = self.player.take() {
                if !old.empty() {
                    let dur = Duration::from_secs(self.crossfade_secs as u64);
                    let now = Instant::now();
                    self.fading_out = Some((old, now, dur));
                    player.set_volume(0.0);
                    player.append(source);
                    player.play();
                    self.player = Some(player);
                    self.fade_in_started = Some((now, dur));
                    return;
                }
                old.stop();
            }
        } else if let Some(old) = self.player.take() {
            old.stop();
        }
        self.fade_in_started = None;
        player.set_volume(self.effective_volume());
        player.append(source);
        player.play();
        self.player = Some(player);
    }

    pub fn seek(&self, pos: Duration) -> Result<(), String> {
        let Some(player) = &self.player else {
            return Err("Nothing is playing".to_string());
        };
        player
            .try_seek(pos)
            .map_err(|error| format!("seek unsupported for this format: {error}"))
    }

    pub fn pause(&self) {
        if let Some(player) = &self.player {
            player.pause();
        }
    }

    pub fn resume(&self) {
        if let Some(player) = &self.player {
            player.play();
        }
    }

    pub fn stop(&mut self) {
        if let Some((old, _, _)) = self.fading_out.take() {
            old.stop();
        }
        self.fade_in_started = None;
        if let Some(old) = self.player.take() {
            old.stop();
        }
    }

    pub fn position(&self) -> Duration {
        self.player
            .as_ref()
            .map(Player::get_pos)
            .unwrap_or(Duration::ZERO)
    }

    pub fn is_finished(&self) -> bool {
        self.player
            .as_ref()
            .map(|player| player.empty() || player.get_pos() > Duration::from_secs(24 * 3600))
            .unwrap_or(false)
    }

    pub fn has_player(&self) -> bool {
        self.player.is_some()
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new(&DspConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_audio_device_prefers_env_then_file() {
        assert_eq!(
            resolve_preferred_device(Some("  swordfish  "), Some("file-device")),
            Some("swordfish".to_string())
        );
        assert_eq!(
            resolve_preferred_device(Some("  "), Some(" file-device\n")),
            Some("file-device".to_string())
        );
        assert_eq!(resolve_preferred_device(None, Some("  ")), None);
    }

    #[test]
    fn preferred_audio_device_reads_data_dir_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("audio-device.txt"), "alsa_output.test\n").unwrap();
        let previous = std::env::var_os("SONARIUM_AUDIO_DEVICE");
        std::env::remove_var("SONARIUM_AUDIO_DEVICE");
        assert_eq!(
            preferred_audio_device(Some(dir.path())),
            Some("alsa_output.test".to_string())
        );
        if let Some(value) = previous {
            std::env::set_var("SONARIUM_AUDIO_DEVICE", value);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn matches_pipewire_sinks_by_node_name_or_description() {
        let dump = serde_json::json!([
            {
                "id": 57,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Sink",
                        "node.name": "alsa_output.usb-Sharkoon_Sharkoon_Gaming_DAC_Pro_S-00.analog-stereo",
                        "node.description": "Sharkoon Gaming DAC Pro S Analog Stereo"
                    }
                }
            },
            {
                "id": 83,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Sink",
                        "node.name": "easyeffects_sink",
                        "node.description": "Easy Effects Sink"
                    }
                }
            }
        ]);
        assert_eq!(
            match_pipewire_sink_id(
                &dump,
                "alsa_output.usb-Sharkoon_Sharkoon_Gaming_DAC_Pro_S-00.analog-stereo"
            ),
            Some("57".to_string())
        );
        assert_eq!(
            match_pipewire_sink_id(&dump, "Sharkoon Gaming DAC Pro S Analog Stereo"),
            Some("57".to_string())
        );
        assert_eq!(match_pipewire_sink_id(&dump, "missing sink"), None);
    }

    #[test]
    fn volume_and_speed_clamp_non_finite_inputs() {
        let mut engine = AudioEngine::new(&DspConfig::default());
        engine.set_volume(f32::NAN);
        assert_eq!(engine.volume, DEFAULT_VOLUME);
        engine.set_volume(9.0);
        assert_eq!(engine.volume, 1.0);
        engine.set_volume(-2.0);
        assert_eq!(engine.volume, 0.0);
        engine.set_speed(f32::NAN);
        assert_eq!(engine.speed, 1.0);
        engine.set_speed(99.0);
        assert_eq!(engine.speed, 2.0);
        engine.set_speed(0.1);
        assert_eq!(engine.speed, 0.5);
        engine.set_crossfade_secs(255);
        assert_eq!(engine.crossfade_secs(), 10);
    }

    #[test]
    fn replay_gain_caps_at_four_x_and_bit_perfect_bypasses_it() {
        let dsp = DspConfig {
            enabled: true,
            preamp_db: 0.0,
            bands_db: [0.0; 5],
            bit_perfect: false,
        };
        let mut engine = AudioEngine::new(&dsp);
        engine.set_volume(0.25);
        engine.set_replay_gain(200.0);
        assert_eq!(clamp_replay_gain(200.0), 4.0);
        assert!((engine.effective_volume() - 1.0).abs() < 1e-6);
        engine.set_replay_gain(f32::NAN);
        assert_eq!(clamp_replay_gain(f32::NAN), 1.0);
        engine.set_replay_gain(2.0);
        assert!((engine.effective_volume() - 0.5).abs() < 1e-6);
        engine.dsp().set_bit_perfect(true);
        assert!((engine.effective_volume() - 0.25).abs() < 1e-6);
    }
}
