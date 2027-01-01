use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, oneshot};

pub const MPD_PORT_START: u16 = 6600;
pub const MPD_PORT_END: u16 = 6609;
const MPD_GREETING: &str = "OK MPD 0.23.5\n";

#[derive(Clone, Debug)]
pub enum MpdCommand {
    Play(Option<usize>),
    Pause(Option<bool>),
    Stop,
    Next,
    Previous,
    SeekMs(u64),
    Volume(f32),
    SetRandom(bool),
    SetRepeat(bool),
    SetSingle(bool),
    ClearQueue,
}

#[derive(Clone, Debug, Default)]
pub struct MpdTrackInfo {
    pub file: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: f64,
    pub pos: usize,
}

impl MpdTrackInfo {
    pub fn apply_privacy_shield(&mut self) {
        self.file = format!("sonarium-{}", self.pos);
        self.title = "Sonarium".to_string();
        self.artist.clear();
        self.album.clear();
        self.duration_secs = 0.0;
    }
}

#[derive(Clone, Debug, Default)]
pub struct MpdStateSnapshot {
    pub playing: bool,
    pub stopped: bool,
    pub volume_pct: u8,
    pub random: bool,
    pub repeat: bool,
    pub single: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub current: Option<MpdTrackInfo>,
    pub queue: Vec<MpdTrackInfo>,
}

impl MpdStateSnapshot {
    pub fn apply_privacy_shield(&mut self) {
        if let Some(current) = &mut self.current {
            current.apply_privacy_shield();
        }
        for item in &mut self.queue {
            item.apply_privacy_shield();
        }
        self.duration_secs = 0.0;
    }
}

struct SharedMpd {
    snapshot: Mutex<MpdStateSnapshot>,
    cmd_tx: Sender<MpdCommand>,
    idle_tx: broadcast::Sender<&'static str>,
    stop_flag: AtomicBool,
}

pub struct MpdServerHandle {
    pub port: u16,
    shared: Arc<SharedMpd>,
    cmd_rx: Receiver<MpdCommand>,
}

impl MpdServerHandle {
    pub fn start() -> Result<Self, String> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (idle_tx, _) = broadcast::channel(32);
        let shared = Arc::new(SharedMpd {
            snapshot: Mutex::new(MpdStateSnapshot::default()),
            cmd_tx,
            idle_tx,
            stop_flag: AtomicBool::new(false),
        });

        let (ready_tx, ready_rx) = mpsc::channel::<Result<u16, String>>();
        let server_shared = Arc::clone(&shared);

        thread::Builder::new()
            .name("sonarium-mpd".to_string())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = ready_tx.send(Err(format!("MPD runtime error: {err}")));
                        return;
                    }
                };
                rt.block_on(run_server(server_shared, ready_tx));
            })
            .map_err(|err| format!("Failed to spawn MPD thread: {err}"))?;

        let port = ready_rx
            .recv()
            .map_err(|_| "MPD server exited before reporting ready".to_string())??;

        Ok(Self {
            port,
            shared,
            cmd_rx,
        })
    }

    pub fn update_snapshot(&self, snapshot: MpdStateSnapshot) {
        if let Ok(mut guard) = self.shared.snapshot.lock() {
            let changed_player = guard.playing != snapshot.playing
                || guard.stopped != snapshot.stopped
                || guard.current.as_ref().map(|c| &c.file)
                    != snapshot.current.as_ref().map(|c| &c.file);
            let changed_mixer = guard.volume_pct != snapshot.volume_pct;
            let changed_options = guard.random != snapshot.random
                || guard.repeat != snapshot.repeat
                || guard.single != snapshot.single;
            let changed_queue = guard.queue.len() != snapshot.queue.len();
            *guard = snapshot;
            if changed_player {
                let _ = self.shared.idle_tx.send("player");
            }
            if changed_mixer {
                let _ = self.shared.idle_tx.send("mixer");
            }
            if changed_options {
                let _ = self.shared.idle_tx.send("options");
            }
            if changed_queue {
                let _ = self.shared.idle_tx.send("playlist");
            }
        }
    }

    pub fn drain_commands(&self) -> Vec<MpdCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }

    pub fn stop(&self) {
        self.shared.stop_flag.store(true, Ordering::Relaxed);
        let _ = self.shared.idle_tx.send("shutdown");
    }
}

impl Drop for MpdServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn bind_first_port() -> Result<(TcpListener, u16), String> {
    for port in MPD_PORT_START..=MPD_PORT_END {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await {
            return Ok((listener, port));
        }
    }
    Err(format!(
        "No available MPD port in {MPD_PORT_START}..={MPD_PORT_END}"
    ))
}

async fn run_server(shared: Arc<SharedMpd>, ready_tx: Sender<Result<u16, String>>) {
    let (listener, port) = match bind_first_port().await {
        Ok(res) => res,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };
    let _ = ready_tx.send(Ok(port));

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let stop_check = Arc::clone(&shared);
    tokio::spawn(async move {
        loop {
            if stop_check.stop_flag.load(Ordering::Relaxed) {
                let _ = shutdown_tx.send(());
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => break,
            accept = listener.accept() => {
                if let Ok((stream, _)) = accept {
                    let conn_shared = Arc::clone(&shared);
                    tokio::spawn(async move {
                        let _ = handle_connection(conn_shared, stream).await;
                    });
                }
            }
        }
    }
}

fn parse_mpd_line(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escape = false;

    for ch in line.chars() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escape = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if ch.is_whitespace() && !in_quotes {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn format_track(track: &MpdTrackInfo) -> String {
    let mut out = String::new();
    out.push_str(&format!("file: {}\n", track.file));
    if !track.title.is_empty() {
        out.push_str(&format!("Title: {}\n", track.title));
    }
    if !track.artist.is_empty() {
        out.push_str(&format!("Artist: {}\n", track.artist));
    }
    if !track.album.is_empty() {
        out.push_str(&format!("Album: {}\n", track.album));
    }
    out.push_str(&format!("Time: {}\n", track.duration_secs.round() as u64));
    out.push_str(&format!("duration: {:.3}\n", track.duration_secs));
    out.push_str(&format!("Pos: {}\n", track.pos));
    out.push_str(&format!("Id: {}\n", track.pos + 1));
    out
}

fn format_status(snap: &MpdStateSnapshot) -> String {
    let state = if snap.stopped {
        "stop"
    } else if snap.playing {
        "play"
    } else {
        "pause"
    };
    let mut out = String::new();
    out.push_str(&format!("volume: {}\n", snap.volume_pct));
    out.push_str(&format!("repeat: {}\n", u8::from(snap.repeat)));
    out.push_str(&format!("random: {}\n", u8::from(snap.random)));
    out.push_str(&format!("single: {}\n", u8::from(snap.single)));
    out.push_str("consume: 0\n");
    out.push_str("playlist: 1\n");
    out.push_str(&format!("playlistlength: {}\n", snap.queue.len()));
    out.push_str(&format!("state: {state}\n"));
    if let Some(cur) = &snap.current {
        out.push_str(&format!("song: {}\n", cur.pos));
        out.push_str(&format!("songid: {}\n", cur.pos + 1));
        out.push_str(&format!(
            "time: {}:{}\n",
            snap.position_secs.round() as u64,
            snap.duration_secs.round() as u64
        ));
        out.push_str(&format!("elapsed: {:.3}\n", snap.position_secs));
        out.push_str(&format!("duration: {:.3}\n", snap.duration_secs));
    }
    out
}

enum CmdResult {
    Ok(String),
    Close,
    Error(u32, String),
}

fn execute_command(shared: &SharedMpd, tokens: &[String]) -> CmdResult {
    let Some(cmd) = tokens.first().map(|s| s.to_ascii_lowercase()) else {
        return CmdResult::Ok(String::new());
    };
    let snap = shared
        .snapshot
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    match cmd.as_str() {
        "ping" => CmdResult::Ok(String::new()),
        "close" => CmdResult::Close,
        "commands" => {
            let list = [
                "clear",
                "close",
                "commands",
                "currentsong",
                "idle",
                "next",
                "noidle",
                "pause",
                "ping",
                "play",
                "playlistinfo",
                "previous",
                "random",
                "repeat",
                "seekcur",
                "setvol",
                "single",
                "status",
                "stop",
            ];
            let body = list
                .iter()
                .map(|c| format!("command: {c}\n"))
                .collect::<String>();
            CmdResult::Ok(body)
        }
        "notcommands" | "tagtypes" | "decoders" => CmdResult::Ok(String::new()),
        "status" => CmdResult::Ok(format_status(&snap)),
        "currentsong" => {
            if let Some(cur) = &snap.current {
                CmdResult::Ok(format_track(cur))
            } else {
                CmdResult::Ok(String::new())
            }
        }
        "playlistinfo" => {
            let mut body = String::new();
            for item in &snap.queue {
                body.push_str(&format_track(item));
            }
            CmdResult::Ok(body)
        }
        "play" => {
            let pos = tokens.get(1).and_then(|s| s.parse::<usize>().ok());
            let _ = shared.cmd_tx.send(MpdCommand::Play(pos));
            CmdResult::Ok(String::new())
        }
        "pause" => {
            let flag = tokens.get(1).and_then(|s| match s.as_str() {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            });
            let _ = shared.cmd_tx.send(MpdCommand::Pause(flag));
            CmdResult::Ok(String::new())
        }
        "stop" => {
            let _ = shared.cmd_tx.send(MpdCommand::Stop);
            CmdResult::Ok(String::new())
        }
        "next" => {
            let _ = shared.cmd_tx.send(MpdCommand::Next);
            CmdResult::Ok(String::new())
        }
        "previous" => {
            let _ = shared.cmd_tx.send(MpdCommand::Previous);
            CmdResult::Ok(String::new())
        }
        "seekcur" => {
            if let Some(secs) = tokens.get(1).and_then(|s| s.parse::<f64>().ok()) {
                let ms = (secs.max(0.0) * 1000.0) as u64;
                let _ = shared.cmd_tx.send(MpdCommand::SeekMs(ms));
                CmdResult::Ok(String::new())
            } else {
                CmdResult::Error(2, "Invalid seekcur argument".to_string())
            }
        }
        "setvol" => {
            if let Some(vol) = tokens.get(1).and_then(|s| s.parse::<u8>().ok()) {
                let _ = shared
                    .cmd_tx
                    .send(MpdCommand::Volume((vol.min(100) as f32) / 100.0));
                CmdResult::Ok(String::new())
            } else {
                CmdResult::Error(2, "Invalid setvol argument".to_string())
            }
        }
        "random" => {
            let on = tokens.get(1).is_some_and(|s| s == "1" || s == "true");
            let _ = shared.cmd_tx.send(MpdCommand::SetRandom(on));
            CmdResult::Ok(String::new())
        }
        "repeat" => {
            let on = tokens.get(1).is_some_and(|s| s == "1" || s == "true");
            let _ = shared.cmd_tx.send(MpdCommand::SetRepeat(on));
            CmdResult::Ok(String::new())
        }
        "single" => {
            let on = tokens.get(1).is_some_and(|s| s == "1" || s == "true");
            let _ = shared.cmd_tx.send(MpdCommand::SetSingle(on));
            CmdResult::Ok(String::new())
        }
        "clear" => {
            let _ = shared.cmd_tx.send(MpdCommand::ClearQueue);
            CmdResult::Ok(String::new())
        }
        _ => CmdResult::Error(5, format!("unknown command \"{cmd}\"")),
    }
}

async fn handle_connection(shared: Arc<SharedMpd>, stream: TcpStream) -> std::io::Result<()> {
    let (reader, mut writer) = stream.into_split();
    writer.write_all(MPD_GREETING.as_bytes()).await?;
    writer.flush().await?;

    let mut lines = BufReader::new(reader).lines();
    let mut in_list = false;
    let mut list_ok = false;
    let mut queued_cmds: Vec<Vec<String>> = Vec::new();

    while let Some(line) = lines.next_line().await? {
        if shared.stop_flag.load(Ordering::Relaxed) {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens = parse_mpd_line(trimmed);
        if tokens.is_empty() {
            continue;
        }
        let cmd = tokens[0].to_ascii_lowercase();

        if cmd == "command_list_begin" {
            in_list = true;
            list_ok = false;
            queued_cmds.clear();
            continue;
        }
        if cmd == "command_list_ok_begin" {
            in_list = true;
            list_ok = true;
            queued_cmds.clear();
            continue;
        }
        if cmd == "command_list_end" && in_list {
            in_list = false;
            let mut failed = false;
            for (idx, qtokens) in queued_cmds.drain(..).enumerate() {
                match execute_command(&shared, &qtokens) {
                    CmdResult::Ok(body) => {
                        if !body.is_empty() {
                            writer.write_all(body.as_bytes()).await?;
                        }
                        if list_ok {
                            writer.write_all(b"list_OK\n").await?;
                        }
                    }
                    CmdResult::Close => return Ok(()),
                    CmdResult::Error(code, msg) => {
                        let cname = qtokens.first().map(String::as_str).unwrap_or("");
                        let ack = format!("ACK [{code}@{idx}] {{{cname}}} {msg}\n");
                        writer.write_all(ack.as_bytes()).await?;
                        failed = true;
                        break;
                    }
                }
            }
            if !failed {
                writer.write_all(b"OK\n").await?;
            }
            writer.flush().await?;
            continue;
        }

        if in_list {
            queued_cmds.push(tokens);
            continue;
        }

        if cmd == "idle" {
            let filters: Vec<String> = tokens[1..]
                .iter()
                .map(|s| s.to_ascii_lowercase())
                .collect();
            let mut rx = shared.idle_tx.subscribe();
            tokio::select! {
                ev = rx.recv() => {
                    if let Ok(subsys) = ev {
                        if subsys == "shutdown" {
                            break;
                        }
                        if filters.is_empty() || filters.iter().any(|f| f == subsys) {
                            writer.write_all(format!("changed: {subsys}\nOK\n").as_bytes()).await?;
                            writer.flush().await?;
                        } else {
                            writer.write_all(b"OK\n").await?;
                            writer.flush().await?;
                        }
                    }
                }
                next = lines.next_line() => {
                    match next? {
                        Some(l) if l.trim().eq_ignore_ascii_case("noidle") => {
                            writer.write_all(b"OK\n").await?;
                            writer.flush().await?;
                        }
                        _ => break,
                    }
                }
            }
            continue;
        }

        match execute_command(&shared, &tokens) {
            CmdResult::Ok(body) => {
                if !body.is_empty() {
                    writer.write_all(body.as_bytes()).await?;
                }
                writer.write_all(b"OK\n").await?;
                writer.flush().await?;
            }
            CmdResult::Close => break,
            CmdResult::Error(code, msg) => {
                let ack = format!("ACK [{code}@0] {{{cmd}}} {msg}\n");
                writer.write_all(ack.as_bytes()).await?;
                writer.flush().await?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_mpd_arguments() {
        let tokens = parse_mpd_line(r#"find "artist" "Pink \"Floyd\"" "#);
        assert_eq!(tokens, vec!["find", "artist", "Pink \"Floyd\""]);
    }

    #[test]
    fn formats_mpd_status_cleanly() {
        let snap = MpdStateSnapshot {
            playing: true,
            stopped: false,
            volume_pct: 75,
            random: true,
            repeat: false,
            single: false,
            position_secs: 42.5,
            duration_secs: 180.0,
            current: Some(MpdTrackInfo {
                file: "/music/test.flac".to_string(),
                title: "Test".to_string(),
                artist: "Artist".to_string(),
                album: "Album".to_string(),
                duration_secs: 180.0,
                pos: 0,
            }),
            queue: vec![],
        };
        let status = format_status(&snap);
        assert!(status.contains("state: play\n"));
        assert!(status.contains("volume: 75\n"));
        assert!(status.contains("random: 1\n"));
        assert!(status.contains("elapsed: 42.500\n"));
    }

    fn track(pos: usize, title: &str) -> MpdTrackInfo {
        MpdTrackInfo {
            file: format!("/music/secret/{title}.flac"),
            title: title.to_string(),
            artist: "Secret Artist".into(),
            album: "Secret Album".into(),
            duration_secs: 180.0,
            pos,
        }
    }

    #[test]
    fn media_shield_redacts_mpd_current_and_queue_metadata() {
        let mut snap = MpdStateSnapshot {
            playing: true,
            stopped: false,
            volume_pct: 42,
            random: false,
            repeat: true,
            single: false,
            position_secs: 30.0,
            duration_secs: 180.0,
            current: Some(track(0, "Secret Song")),
            queue: vec![track(0, "Secret Song"), track(1, "Other")],
        };
        snap.apply_privacy_shield();
        let current = snap.current.as_ref().unwrap();
        assert_eq!(current.file, "sonarium-0");
        assert_eq!(current.title, "Sonarium");
        assert!(current.artist.is_empty());
        assert!(current.album.is_empty());
        assert_eq!(snap.duration_secs, 0.0);
        for item in &snap.queue {
            assert!(!item.file.contains("/music"));
            assert!(item.artist.is_empty());
            assert!(item.album.is_empty());
        }
        assert_eq!(snap.volume_pct, 42);
        assert!(snap.playing);
    }

}
