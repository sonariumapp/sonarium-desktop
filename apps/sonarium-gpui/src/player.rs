//! Native audio playback for the GPUI shell using rodio (no webview/media
//! element). The output stream stays alive for the lifetime of the app while a
//! fresh `rodio::Player` is created for each loaded track.

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::dsp::{DspConfig, DspSource, DspState};
use crate::library::{clamp_volume, DEFAULT_VOLUME};

pub struct AudioEngine {
    stream: Option<MixerDeviceSink>,
    player: Option<Player>,
    dsp: Arc<DspState>,
    volume: f32,
    speed: f32,
    crossfade_secs: u8,
    fading_out: Option<(Player, Instant, Duration)>,
    fade_in_started: Option<(Instant, Duration)>,
    error: Option<String>,
}

impl AudioEngine {
    pub fn new(dsp_cfg: &DspConfig) -> Self {
        let mut engine = Self {
            stream: None,
            player: None,
            dsp: DspState::new(dsp_cfg),
            volume: DEFAULT_VOLUME,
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
                player.set_volume(self.volume);
            }
        }
    }

    #[allow(dead_code)]
    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.5, 2.0);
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
                old.set_volume(self.volume * (1.0 - frac));
            }
        }
        if let Some((started, dur)) = self.fade_in_started {
            let frac = (started.elapsed().as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
            if let Some(player) = &self.player {
                player.set_volume(self.volume * frac);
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
        match DeviceSinkBuilder::open_default_sink() {
            Ok(stream) => {
                self.stream = Some(stream);
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(format!("No audio output device: {error}"));
                false
            }
        }
    }

    /// Loads and starts a decoded local file. Returns an error string suitable
    /// for the status bar when the file or audio device cannot be opened.
    pub fn play(&mut self, path: &Path) -> Result<(), String> {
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
        player.set_volume(self.volume);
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
