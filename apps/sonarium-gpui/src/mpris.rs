
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::sync::mpsc::{self, Receiver, Sender};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};
#[cfg(target_os = "linux")]
use std::thread;

#[cfg(target_os = "linux")]
use zbus::fdo;
#[cfg(target_os = "linux")]
use zbus::object_server::SignalEmitter;
#[cfg(target_os = "linux")]
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum MprisCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    SeekRelativeUs(i64),
    SetPositionUs(i64),
    SetVolume(f32),
    SetShuffle(bool),
    SetLoopStatus(String),
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct MprisSnapshot {
    pub playing: bool,
    pub has_track: bool,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub artwork_path: Option<PathBuf>,
    pub volume: f32,
    pub shuffle: bool,
    pub loop_status: &'static str, // "None" | "Playlist" | "Track"
    pub can_go_next: bool,
    pub can_go_prev: bool,
}

/// Redact every identifying field from a media metadata snapshot while
/// keeping playback state and controls available to system media widgets.
pub fn shield_snapshot(mut snapshot: MprisSnapshot) -> MprisSnapshot {
    if snapshot.has_track {
        snapshot.track_id = "/org/sonarium/track/shielded".to_string();
        snapshot.title = "Sonarium".to_string();
    } else {
        snapshot.title.clear();
    }
    snapshot.artist.clear();
    snapshot.album.clear();
    snapshot.artwork_path = None;
    snapshot.duration_ms = 0;
    snapshot
}

impl Default for MprisSnapshot {
    fn default() -> Self {
        Self {
            playing: false,
            has_track: false,
            track_id: "/org/sonarium/track/none".to_string(),
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            duration_ms: 0,
            position_ms: 0,
            artwork_path: None,
            volume: 0.8,
            shuffle: false,
            loop_status: "None",
            can_go_next: false,
            can_go_prev: false,
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::*;

    struct RootInterface;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl RootInterface {
    async fn raise(&self) {}
    async fn quit(&self) {}

    #[zbus(property)]
    async fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    async fn identity(&self) -> &str {
        "Sonarium"
    }

    #[zbus(property)]
    async fn desktop_entry(&self) -> &str {
        "sonarium"
    }

    #[zbus(property)]
    async fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".to_string()]
    }

    #[zbus(property)]
    async fn supported_mime_types(&self) -> Vec<String> {
        vec![
            "audio/mpeg".to_string(),
            "audio/flac".to_string(),
            "audio/mp4".to_string(),
            "audio/ogg".to_string(),
            "audio/wav".to_string(),
        ]
    }
}

struct PlayerInterface {
    state: Arc<Mutex<MprisSnapshot>>,
    cmd_tx: Sender<MprisCommand>,
}

impl PlayerInterface {
    fn build_metadata(snap: &MprisSnapshot) -> HashMap<String, OwnedValue> {
        let mut map: HashMap<String, OwnedValue> = HashMap::new();
        if !snap.has_track {
            return map;
        }
        if let Ok(path) = ObjectPath::try_from(snap.track_id.as_str()) {
            if let Ok(v) = OwnedValue::try_from(Value::from(path)) {
                map.insert("mpris:trackid".to_string(), v);
            }
        }
        if !snap.title.trim().is_empty() {
            if let Ok(v) = OwnedValue::try_from(Value::from(snap.title.clone())) {
                map.insert("xesam:title".to_string(), v);
            }
        }
        if !snap.artist.trim().is_empty() {
            if let Ok(v) = OwnedValue::try_from(Value::from(vec![snap.artist.clone()])) {
                map.insert("xesam:artist".to_string(), v);
            }
        }
        if !snap.album.trim().is_empty() {
            if let Ok(v) = OwnedValue::try_from(Value::from(snap.album.clone())) {
                map.insert("xesam:album".to_string(), v);
            }
        }
        if snap.duration_ms > 0 {
            let len_us = (snap.duration_ms as i64).saturating_mul(1000);
            if let Ok(v) = OwnedValue::try_from(Value::from(len_us)) {
                map.insert("mpris:length".to_string(), v);
            }
        }
        if let Some(art) = &snap.artwork_path {
            if let Ok(url) = url::Url::from_file_path(art) {
                if let Ok(v) = OwnedValue::try_from(Value::from(url.to_string())) {
                    map.insert("mpris:artUrl".to_string(), v);
                }
            }
        }
        map
    }
}

#[cfg(test)]
pub(super) fn build_metadata_for_test(snap: &MprisSnapshot) -> HashMap<String, OwnedValue> {
    PlayerInterface::build_metadata(snap)
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerInterface {
    async fn next(&self) {
        let _ = self.cmd_tx.send(MprisCommand::Next);
    }

    async fn previous(&self) {
        let _ = self.cmd_tx.send(MprisCommand::Previous);
    }

    async fn pause(&self) {
        let _ = self.cmd_tx.send(MprisCommand::Pause);
    }

    async fn play_pause(&self) {
        let _ = self.cmd_tx.send(MprisCommand::PlayPause);
    }

    async fn stop(&self) {
        let _ = self.cmd_tx.send(MprisCommand::Stop);
    }

    async fn play(&self) {
        let _ = self.cmd_tx.send(MprisCommand::Play);
    }

    async fn seek(&self, offset: i64) {
        let _ = self.cmd_tx.send(MprisCommand::SeekRelativeUs(offset));
    }

    async fn set_position(&self, _track_id: ObjectPath<'_>, position: i64) {
        let _ = self.cmd_tx.send(MprisCommand::SetPositionUs(position));
    }

    #[zbus(property)]
    async fn playback_status(&self) -> String {
        let snap = self.state.lock().unwrap();
        if snap.playing {
            "Playing".to_string()
        } else if snap.has_track {
            "Paused".to_string()
        } else {
            "Stopped".to_string()
        }
    }

    #[zbus(property)]
    async fn loop_status(&self) -> String {
        self.state.lock().unwrap().loop_status.to_string()
    }

    #[zbus(property)]
    async fn set_loop_status(&self, status: String) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::SetLoopStatus(status));
        Ok(())
    }

    #[zbus(property)]
    async fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    async fn shuffle(&self) -> bool {
        self.state.lock().unwrap().shuffle
    }

    #[zbus(property)]
    async fn set_shuffle(&self, value: bool) -> fdo::Result<()> {
        let _ = self.cmd_tx.send(MprisCommand::SetShuffle(value));
        Ok(())
    }

    #[zbus(property)]
    async fn metadata(&self) -> HashMap<String, OwnedValue> {
        let snap = self.state.lock().unwrap().clone();
        Self::build_metadata(&snap)
    }

    #[zbus(property)]
    async fn volume(&self) -> f64 {
        self.state.lock().unwrap().volume as f64
    }

    #[zbus(property)]
    async fn set_volume(&self, value: f64) -> fdo::Result<()> {
        let clamped = (value as f32).clamp(0.0, 1.0);
        let _ = self.cmd_tx.send(MprisCommand::SetVolume(clamped));
        Ok(())
    }

    #[zbus(property)]
    async fn position(&self) -> i64 {
        (self.state.lock().unwrap().position_ms as i64).saturating_mul(1000)
    }

    #[zbus(property)]
    async fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    async fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    async fn can_go_next(&self) -> bool {
        self.state.lock().unwrap().can_go_next
    }

    #[zbus(property)]
    async fn can_go_previous(&self) -> bool {
        self.state.lock().unwrap().can_go_prev
    }

    #[zbus(property)]
    async fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn can_seek(&self) -> bool {
        self.state.lock().unwrap().duration_ms > 0
    }

    #[zbus(property)]
    async fn can_control(&self) -> bool {
        true
    }
}

pub struct MprisHandle {
    state: Arc<Mutex<MprisSnapshot>>,
    notify_tx: tokio::sync::mpsc::UnboundedSender<()>,
    cmd_rx: Receiver<MprisCommand>,
    last_pushed: MprisSnapshot,
}

impl MprisHandle {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(MprisSnapshot::default()));
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (notify_tx, mut notify_rx) = tokio::sync::mpsc::unbounded_channel::<()>();

        let state_bg = state.clone();
        let _ = thread::Builder::new()
            .name("sonarium-mpris".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let player_iface = PlayerInterface {
                        state: state_bg,
                        cmd_tx,
                    };
                    let Ok(conn) = zbus::connection::Builder::session()
                        .and_then(|b| b.name("org.mpris.MediaPlayer2.sonarium"))
                        .and_then(|b| b.serve_at("/org/mpris/MediaPlayer2", RootInterface))
                        .and_then(|b| b.serve_at("/org/mpris/MediaPlayer2", player_iface))
                        .map(|b| b.build())
                    else {
                        return;
                    };
                    let Ok(conn) = conn.await else {
                        return;
                    };

                    while notify_rx.recv().await.is_some() {
                        // drain bursty updates
                        while notify_rx.try_recv().is_ok() {}
                        if let Ok(iface_ref) = conn
                            .object_server()
                            .interface::<_, PlayerInterface>("/org/mpris/MediaPlayer2")
                            .await
                        {
                            let iface = iface_ref.get().await;
                            let emitter = SignalEmitter::new(&conn, "/org/mpris/MediaPlayer2");
                            if let Ok(emitter) = emitter {
                                let _ = iface.playback_status_changed(&emitter).await;
                                let _ = iface.metadata_changed(&emitter).await;
                                let _ = iface.volume_changed(&emitter).await;
                                let _ = iface.shuffle_changed(&emitter).await;
                                let _ = iface.loop_status_changed(&emitter).await;
                                let _ = iface.can_go_next_changed(&emitter).await;
                                let _ = iface.can_go_previous_changed(&emitter).await;
                                let _ = iface.can_seek_changed(&emitter).await;
                            }
                        }
                    }
                });
            });

        Self {
            state,
            notify_tx,
            cmd_rx,
            last_pushed: MprisSnapshot::default(),
        }
    }

    pub fn update(&mut self, snapshot: MprisSnapshot) {
        let meta_changed = snapshot.playing != self.last_pushed.playing
            || snapshot.has_track != self.last_pushed.has_track
            || snapshot.track_id != self.last_pushed.track_id
            || snapshot.title != self.last_pushed.title
            || snapshot.artist != self.last_pushed.artist
            || (snapshot.volume - self.last_pushed.volume).abs() > 0.005
            || snapshot.shuffle != self.last_pushed.shuffle
            || snapshot.loop_status != self.last_pushed.loop_status
            || snapshot.can_go_next != self.last_pushed.can_go_next
            || snapshot.can_go_prev != self.last_pushed.can_go_prev;
        if let Ok(mut guard) = self.state.lock() {
            *guard = snapshot.clone();
        }
        if meta_changed {
            self.last_pushed = snapshot;
            let _ = self.notify_tx.send(());
        }
    }

    pub fn poll_commands(&self) -> Vec<MprisCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }
}
}

#[cfg(target_os = "linux")]
pub use linux_impl::MprisHandle;

#[cfg(not(target_os = "linux"))]
pub struct MprisHandle;

#[cfg(not(target_os = "linux"))]
impl MprisHandle {
    pub fn new() -> Self {
        Self
    }

    pub fn update(&mut self, _snapshot: MprisSnapshot) {}

    pub fn poll_commands(&self) -> Vec<MprisCommand> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_shield_redacts_mpris_metadata_and_artwork() {
        let snap = MprisSnapshot {
            playing: true,
            has_track: true,
            track_id: "/org/sonarium/track/local_4".into(),
            title: "Secret Song".into(),
            artist: "Secret Artist".into(),
            album: "Secret Album".into(),
            duration_ms: 210_000,
            position_ms: 42_000,
            artwork_path: Some(PathBuf::from("/tmp/cover.jpg")),
            volume: 0.6,
            shuffle: true,
            loop_status: "None",
            can_go_next: true,
            can_go_prev: true,
        };
        let shielded = shield_snapshot(snap);
        assert!(shielded.playing);
        assert!(shielded.has_track);
        assert_eq!(shielded.title, "Sonarium");
        assert!(shielded.artist.is_empty());
        assert!(shielded.album.is_empty());
        assert!(shielded.artwork_path.is_none());
        assert_eq!(shielded.duration_ms, 0);
        assert_eq!(shielded.position_ms, 42_000);
        assert!(shielded.can_go_next);
        assert!(shielded.can_go_prev);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn shielded_mpris_metadata_has_no_track_details() {
        let snap = shield_snapshot(MprisSnapshot {
            has_track: true,
            title: "Secret Song".into(),
            artist: "Secret Artist".into(),
            album: "Secret Album".into(),
            artwork_path: Some(PathBuf::from("/tmp/cover.jpg")),
            ..MprisSnapshot::default()
        });
        let map = linux_impl::build_metadata_for_test(&snap);
        let mut keys: Vec<String> = map.keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            vec!["mpris:trackid".to_string(), "xesam:title".to_string()]
        );
    }
}
