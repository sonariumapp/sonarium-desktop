
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use sonarium_core::history::stats::top_lists::{TopArtist, TopTrack};
use sonarium_core::history::types::{HistoryEntry, PlayEvent, PlayEventKind, TrackSnapshot};
use sonarium_core::history::open_history;

#[derive(Debug, Default)]
pub struct HistorySnapshot {
    pub total_plays: i64,
    pub recent: Vec<HistoryEntry>,
    pub top_artists: Vec<TopArtist>,
    pub top_tracks: Vec<TopTrack>,
}

enum HistoryCmd {
    RecordPlay {
        title: String,
        artist: String,
        album: Option<String>,
        duration_ms: Option<i64>,
        provider: String,
        provider_id: String,
    },
    Refresh {
        from_ms: i64,
    },
    Reload,
}

pub struct HistoryStore {
    tx: Sender<HistoryCmd>,
    rx: Receiver<HistorySnapshot>,
}

impl HistoryStore {
    pub fn new(data_dir: PathBuf) -> Self {
        let (tx, cmd_rx) = mpsc::channel::<HistoryCmd>();
        let (snap_tx, rx) = mpsc::channel::<HistorySnapshot>();

        let _ = thread::Builder::new()
            .name("sonarium-history".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                rt.block_on(async move {
                    let db_path = data_dir.join("history.db");
                    let Ok((mut db, _)) = open_history(&db_path).await else {
                        return;
                    };

                    // load on boot
                    let initial = fetch_snapshot(&db, 0).await;
                    let _ = snap_tx.send(initial);

                    while let Ok(cmd) = cmd_rx.recv() {
                        match cmd {
                            HistoryCmd::RecordPlay {
                                title,
                                artist,
                                album,
                                duration_ms,
                                provider,
                                provider_id,
                            } => {
                                let now_ms = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .map(|d| d.as_millis() as i64)
                                    .unwrap_or(0);
                                let play_id = format!("gpui-{now_ms}");
                                let artists = if artist.trim().is_empty() {
                                    vec!["Unknown Artist".to_string()]
                                } else {
                                    vec![artist]
                                };
                                let event = PlayEvent {
                                    play_id,
                                    kind: PlayEventKind::Started,
                                    at: now_ms,
                                    position_ms: 0,
                                    seek_to_ms: None,
                                    snapshot: Some(TrackSnapshot {
                                        title,
                                        artists,
                                        album_title: album,
                                        duration_ms,
                                        artwork_url: None,
                                        provider,
                                        provider_id,
                                    }),
                                };
                                let _ = db.record_event(event).await;
                                let snap = fetch_snapshot(&db, 0).await;
                                let _ = snap_tx.send(snap);
                            }
                            HistoryCmd::Refresh { from_ms } => {
                                let snap = fetch_snapshot(&db, from_ms).await;
                                let _ = snap_tx.send(snap);
                            }
                            HistoryCmd::Reload => {
                                db.close().await;
                                let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
                                let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
                                if let Ok((reopened, _)) = open_history(&db_path).await {
                                    db = reopened;
                                    let snap = fetch_snapshot(&db, 0).await;
                                    let _ = snap_tx.send(snap);
                                }
                            }
                        }
                    }
                });
            });

        Self { tx, rx }
    }

    pub fn record_play(
        &self,
        title: String,
        artist: String,
        album: Option<String>,
        duration_ms: u64,
        provider: &str,
        provider_id: String,
    ) {
        let _ = self.tx.send(HistoryCmd::RecordPlay {
            title,
            artist,
            album,
            duration_ms: if duration_ms > 0 {
                Some(duration_ms as i64)
            } else {
                None
            },
            provider: provider.to_string(),
            provider_id,
        });
    }

    pub fn refresh(&self) {
        self.refresh_range(0);
    }

    pub fn refresh_range(&self, from_ms: i64) {
        let _ = self.tx.send(HistoryCmd::Refresh { from_ms });
    }

    pub fn reload(&self) {
        let _ = self.tx.send(HistoryCmd::Reload);
    }

    pub fn poll(&self) -> Option<HistorySnapshot> {
        let mut latest = None;
        while let Ok(snap) = self.rx.try_recv() {
            latest = Some(snap);
        }
        latest
    }
}

async fn fetch_snapshot(db: &sonarium_core::history::HistoryDb, from_ms: i64) -> HistorySnapshot {
    let (recent, total_plays) = if from_ms > 0 {
        let all = db.entries(500, 0).await.unwrap_or_default();
        let filtered: Vec<HistoryEntry> = all
            .into_iter()
            .filter(|e| e.started_at >= from_ms)
            .collect();
        let count = filtered.len() as i64;
        (filtered.into_iter().take(50).collect(), count)
    } else {
        let total = db.count_plays().await.unwrap_or(0);
        let rec = db.entries(50, 0).await.unwrap_or_default();
        (rec, total)
    };
    let top_artists = db.top_artists(from_ms, i64::MAX, 8).await.unwrap_or_default();
    let top_tracks = db.top_tracks(from_ms, i64::MAX, 8).await.unwrap_or_default();
    HistorySnapshot {
        total_plays,
        recent,
        top_artists,
        top_tracks,
    }
}
