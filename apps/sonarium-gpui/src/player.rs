//! Native audio playback for the GPUI shell using rodio (no webview/media
//! element). The output stream stays alive for the lifetime of the app while a
//! fresh `rodio::Player` is created for each loaded track.

use std::path::Path;
use std::time::Duration;

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::library::{clamp_volume, DEFAULT_VOLUME};

pub struct AudioEngine {
    stream: Option<MixerDeviceSink>,
    player: Option<Player>,
    volume: f32,
    error: Option<String>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let mut engine = Self {
            stream: None,
            player: None,
            volume: DEFAULT_VOLUME,
            error: None,
        };
        engine.ensure_stream();
        engine
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = clamp_volume(volume);
        if let Some(player) = &self.player {
            player.set_volume(self.volume);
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
        // Dropping the previous player stops whatever was playing before.
        self.player = None;
        let player = Player::connect_new(stream.mixer());
        player.set_volume(self.volume);
        player.append(decoder);
        player.play();
        self.player = Some(player);
        self.error = None;
        Ok(())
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
        self.player = None;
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
        Self::new()
    }
}
