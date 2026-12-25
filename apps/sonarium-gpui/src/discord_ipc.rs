//! Discord IPC transport.
//!
//! Discord clients speak a small framed JSON protocol over a local socket
//! (unix socket on Linux/macOS, named pipe on Windows). The official client,
//! Vesktop, WebCord, ArmCord and the Flatpak/Snap builds all expose the same
//! protocol but in different runtime directories, so discovery is the part
//! that actually breaks in practice.
//!
//! This module owns discovery, the handshake, ping/pong and SET_ACTIVITY. It
//! deliberately does not depend on a client crate: the protocol is stable and
//! a reader thread is needed to answer PING frames, otherwise Discord drops
//! the connection after roughly a minute.

use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

const MAX_FRAME_BYTES: usize = 256 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(unix)]
const READ_TIMEOUT: Duration = Duration::from_secs(1);

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

#[derive(Debug)]
pub struct IpcError(pub String);

impl fmt::Display for IpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for IpcError {}

impl From<io::Error> for IpcError {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for IpcError {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

pub struct Connection {
    writer: Mutex<Stream>,
    closed: Arc<AtomicBool>,
    socket: PathBuf,
    client: String,
}

impl Connection {
    pub fn connect(client_id: &str) -> Result<Self, IpcError> {
        let mut attempts: Vec<String> = Vec::new();

        for path in candidate_paths() {
            match Self::connect_path(client_id, &path) {
                Ok(connection) => {
                    log::info!(
                        "discord ipc connected to {} ({})",
                        connection.client,
                        connection.socket.display()
                    );
                    return Ok(connection);
                }
                Err(error) => attempts.push(format!("{}: {error}", path.display())),
            }
        }

        if attempts.is_empty() {
            return Err(IpcError(
                "no discord ipc socket was found; is discord, vesktop or another client running?".into(),
            ));
        }

        Err(IpcError(format!(
            "no discord ipc socket accepted the handshake ({})",
            attempts.join("; ")
        )))
    }

    pub(crate) fn connect_path(client_id: &str, path: &Path) -> Result<Self, IpcError> {
        let mut stream = open_stream(path)?;
        set_read_timeout(&stream)?;

        write_frame(
            &mut stream,
            OP_HANDSHAKE,
            &json!({ "v": 1, "client_id": client_id }),
        )?;

        if !wait_for_ready(&mut stream)? {
            return Err(IpcError("discord closed the connection during the handshake".into()));
        }

        let reader = stream.try_clone().map_err(IpcError::from)?;
        let closed = Arc::new(AtomicBool::new(false));
        spawn_reader(reader, closed.clone());

        Ok(Self {
            writer: Mutex::new(stream),
            closed,
            socket: path.to_path_buf(),
            client: client_label(path),
        })
    }

    #[allow(dead_code)]
    pub fn client(&self) -> &str {
        &self.client
    }

    #[allow(dead_code)]
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    pub fn is_connected(&self) -> bool {
        !self.closed.load(Ordering::Relaxed)
    }

    pub fn set_activity(&self, activity: Option<&Value>) -> Result<(), IpcError> {
        if !self.is_connected() {
            return Err(IpcError("discord ipc is disconnected".into()));
        }

        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": activity,
            },
            "nonce": nonce(),
        });

        self.send(OP_FRAME, &payload)
    }

    pub fn clear_activity(&self) -> Result<(), IpcError> {
        self.set_activity(None)
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        let _ = self.send(OP_CLOSE, &json!({}));
    }

    fn send(&self, opcode: u32, payload: &Value) -> Result<(), IpcError> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| IpcError("discord ipc write lock is poisoned".into()))?;
        write_frame(&mut *writer, opcode, payload)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

fn nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    format!("sonarium-{nanos}")
}

fn spawn_reader(mut reader: Stream, closed: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("discord-ipc".to_string())
        .stack_size(128 * 1024)
        .spawn(move || {
        let mut writer = match reader.try_clone() {
            Ok(writer) => writer,
            Err(error) => {
                log::debug!("discord ipc reader clone failed: {error}");
                closed.store(true, Ordering::Relaxed);
                return;
            }
        };

        loop {
            if closed.load(Ordering::Relaxed) {
                break;
            }

            match read_frame(&mut reader) {
                Ok(Some((OP_PING, data))) => {
                    if let Err(error) = write_frame(&mut writer, OP_PONG, &data) {
                        log::debug!("discord ipc pong failed: {error}");
                        closed.store(true, Ordering::Relaxed);
                        break;
                    }
                }
                Ok(Some((OP_CLOSE, _))) => {
                    log::debug!("discord closed the ipc connection");
                    closed.store(true, Ordering::Relaxed);
                    break;
                }
                Ok(Some(_)) => {}
                Ok(None) => {}
                Err(error) => {
                    log::debug!("discord ipc read stopped: {error}");
                    closed.store(true, Ordering::Relaxed);
                    break;
                }
            }
        }
        });
}

fn wait_for_ready(stream: &mut Stream) -> Result<bool, IpcError> {
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;

    loop {
        match read_frame(stream)? {
            Some((OP_PING, data)) => write_frame(stream, OP_PONG, &data)?,
            Some((OP_CLOSE, _)) => return Ok(false),
            Some((OP_FRAME, value)) => {
                let event = value.get("evt").and_then(Value::as_str);
                match event {
                    Some("READY") => return Ok(true),
                    Some("ERROR") => {
                        let message = value
                            .get("data")
                            .and_then(|data| data.get("message"))
                            .and_then(Value::as_str)
                            .unwrap_or("discord rejected the handshake");
                        return Err(IpcError(message.to_string()));
                    }
                    _ => {}
                }
            }
            Some(_) => {}
            None => {
                if Instant::now() >= deadline {
                    return Ok(false);
                }
            }
        }
    }
}

fn write_frame(stream: &mut Stream, opcode: u32, payload: &Value) -> Result<(), IpcError> {
    let body = serde_json::to_vec(payload)?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(IpcError("discord ipc frame is too large".into()));
    }
    stream.write_all(&opcode.to_le_bytes())?;
    stream.write_all(&(body.len() as u32).to_le_bytes())?;
    stream.write_all(&body)?;
    stream.flush()?;
    Ok(())
}

fn read_frame(stream: &mut Stream) -> Result<Option<(u32, Value)>, IpcError> {
    let mut header = [0u8; 8];
    match stream.read_exact(&mut header) {
        Ok(()) => {}
        Err(error)
            if error.kind() == io::ErrorKind::WouldBlock
                || error.kind() == io::ErrorKind::TimedOut =>
        {
            return Ok(None)
        }
        Err(error) => return Err(IpcError::from(error)),
    }

    let opcode = u32::from_le_bytes(header[0..4].try_into().unwrap_or_default());
    let length = u32::from_le_bytes(header[4..8].try_into().unwrap_or_default()) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(IpcError("discord ipc sent an oversized frame".into()));
    }

    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok(Some((opcode, value)))
}

#[cfg(unix)]
fn open_stream(path: &Path) -> Result<Stream, IpcError> {
    Stream::connect(path).map_err(IpcError::from)
}

#[cfg(windows)]
fn open_stream(path: &Path) -> Result<Stream, IpcError> {
    use std::os::windows::fs::OpenOptionsExt;

    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .access_mode(0x3)
        .open(path)
        .map_err(IpcError::from)
}

#[cfg(unix)]
fn set_read_timeout(stream: &Stream) -> Result<(), IpcError> {
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(IpcError::from)
}

#[cfg(windows)]
fn set_read_timeout(_stream: &Stream) -> Result<(), IpcError> {
    Ok(())
}

#[cfg(unix)]
pub fn candidate_paths() -> Vec<PathBuf> {
    if let Ok(explicit) = std::env::var("SONARIUM_DISCORD_IPC") {
        return vec![PathBuf::from(explicit)];
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() {
                roots.push(PathBuf::from(value));
            }
        }
    }
    roots.push(PathBuf::from("/tmp"));

    if let Ok(uid) = std::env::var("UID") {
        roots.push(PathBuf::from(format!("/run/user/{uid}")));
    }

    candidate_paths_from(&roots)
        .into_iter()
        .filter(|path| path.exists())
        .collect()
}

#[cfg(windows)]
pub fn candidate_paths() -> Vec<PathBuf> {
    if let Ok(explicit) = std::env::var("SONARIUM_DISCORD_IPC") {
        return vec![PathBuf::from(explicit)];
    }

    (0..10)
        .map(|index| PathBuf::from(format!(r"\\?\pipe\discord-ipc-{index}")))
        .collect()
}

#[cfg(unix)]
const CLIENT_SUBPATHS: &[&str] = &[
    "",
    "app/com.discordapp.Discord/",
    "app/com.discordapp.DiscordCanary/",
    "app/com.discordapp.DiscordPTB/",
    "app/dev.vencord.Vesktop/",
    "app/io.github.spacingbat3.webcord/",
    "app/io.github.armcord.ArmCord/",
    "app/de.armcord.ArmCord/",
    ".flatpak/com.discordapp.Discord/xdg-run/",
    ".flatpak/dev.vencord.Vesktop/xdg-run/",
    ".flatpak/io.github.spacingbat3.webcord/xdg-run/",
    "snap.discord/",
    "snap.discord-canary/",
];

#[cfg(unix)]
fn candidate_paths_from(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();

    for root in roots {
        for index in 0..10 {
            for subpath in CLIENT_SUBPATHS {
                let path = root.join(subpath).join(format!("discord-ipc-{index}"));
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }

    paths
}

fn client_label(path: &Path) -> String {
    let value = path.to_string_lossy().to_lowercase();
    let client = if value.contains("vesktop") || value.contains("vencord") {
        "Vesktop"
    } else if value.contains("webcord") {
        "WebCord"
    } else if value.contains("armcord") {
        "ArmCord"
    } else if value.contains("canary") {
        "Discord Canary"
    } else if value.contains("ptb") {
        "Discord PTB"
    } else {
        "Discord"
    };

    if value.contains("snap") {
        format!("{client} (snap)")
    } else if value.contains("flatpak") || value.contains("/app/") {
        format!("{client} (flatpak)")
    } else {
        client.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let mut buffer: Vec<u8> = Vec::new();
        let payload = json!({ "cmd": "SET_ACTIVITY", "args": { "pid": 1 } });
        write_frame_to(&mut buffer, OP_FRAME, &payload).unwrap();

        let (opcode, value) = read_frame_from(&mut buffer.as_slice()).unwrap().unwrap();
        assert_eq!(opcode, OP_FRAME);
        assert_eq!(value, payload);
    }

    #[test]
    fn rejects_oversized_frames() {
        let mut buffer: Vec<u8> = Vec::new();
        buffer.extend_from_slice(&OP_FRAME.to_le_bytes());
        buffer.extend_from_slice(&((MAX_FRAME_BYTES + 1) as u32).to_le_bytes());
        assert!(read_frame_from(&mut buffer.as_slice()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn candidates_do_not_duplicate_root_and_app_dir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        std::fs::write(root.join("discord-ipc-0"), b"").unwrap();

        let paths = candidate_paths_from(std::slice::from_ref(&root));
        let count = paths
            .iter()
            .filter(|path| path.file_name().unwrap() == "discord-ipc-0")
            .count();
        assert_eq!(count, CLIENT_SUBPATHS.len());
    }

    #[cfg(unix)]
    #[test]
    fn labels_known_clients() {
        assert_eq!(client_label(Path::new("/run/user/1000/discord-ipc-0")), "Discord");
        assert_eq!(
            client_label(Path::new("/run/user/1000/app/dev.vencord.Vesktop/discord-ipc-0")),
            "Vesktop (flatpak)"
        );
        assert_eq!(
            client_label(Path::new("/tmp/snap.discord/discord-ipc-0")),
            "Discord (snap)"
        );
        assert_eq!(
            client_label(Path::new("/run/user/1000/app/io.github.spacingbat3.webcord/discord-ipc-0")),
            "WebCord (flatpak)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn handshake_activity_and_pong() {
        use std::os::unix::net::UnixListener;

        let directory = tempfile::tempdir().unwrap();
        let socket = directory.path().join("discord-ipc-0");
        let listener = UnixListener::bind(&socket).unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (opcode, value) = read_frame_from(&mut stream).unwrap().unwrap();
            assert_eq!(opcode, OP_HANDSHAKE);
            assert_eq!(value["client_id"], "123456789");
            write_frame_to(
                &mut stream,
                OP_FRAME,
                &json!({ "cmd": "DISPATCH", "evt": "READY", "data": {} }),
            )
            .unwrap();

            let (opcode, value) = read_frame_from(&mut stream).unwrap().unwrap();
            assert_eq!(opcode, OP_FRAME);
            assert_eq!(value["cmd"], "SET_ACTIVITY");
            assert_eq!(value["args"]["activity"]["details"], "Song");

            write_frame_to(&mut stream, OP_PING, &json!({ "nonce": "1" })).unwrap();
            let (opcode, value) = read_frame_from(&mut stream).unwrap().unwrap();
            assert_eq!(opcode, OP_PONG);
            assert_eq!(value["nonce"], "1");
        });

        let connection = Connection::connect_path("123456789", &socket).unwrap();
        connection
            .set_activity(Some(&json!({ "details": "Song" })))
            .unwrap();
        server.join().unwrap();
        connection.close();
    }

    #[test]
    fn oversized_activity_is_rejected() {
        let mut buffer: Vec<u8> = Vec::new();
        let huge = "x".repeat(MAX_FRAME_BYTES + 1);
        let result = write_frame_to(&mut buffer, OP_FRAME, &json!({ "value": huge }));
        assert!(result.is_err());
    }

    fn write_frame_to<W: Write>(writer: &mut W, opcode: u32, payload: &Value) -> Result<(), IpcError> {
        let body = serde_json::to_vec(payload)?;
        if body.len() > MAX_FRAME_BYTES {
            return Err(IpcError("discord ipc frame is too large".into()));
        }
        writer.write_all(&opcode.to_le_bytes())?;
        writer.write_all(&(body.len() as u32).to_le_bytes())?;
        writer.write_all(&body)?;
        Ok(())
    }

    fn read_frame_from<R: Read>(reader: &mut R) -> Result<Option<(u32, Value)>, IpcError> {
        let mut header = [0u8; 8];
        match reader.read_exact(&mut header) {
            Ok(()) => {}
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                return Ok(None)
            }
            Err(error) => return Err(IpcError::from(error)),
        }

        let opcode = u32::from_le_bytes(header[0..4].try_into().unwrap_or_default());
        let length = u32::from_le_bytes(header[4..8].try_into().unwrap_or_default()) as usize;
        if length > MAX_FRAME_BYTES {
            return Err(IpcError("discord ipc sent an oversized frame".into()));
        }

        let mut body = vec![0u8; length];
        reader.read_exact(&mut body)?;
        let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        Ok(Some((opcode, value)))
    }
}
