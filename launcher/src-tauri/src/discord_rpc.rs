//! Lightweight Discord Rich Presence IPC client with zero extra crate dependencies.

use std::{
    env,
    io::{self, Read, Write},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

pub const DEFAULT_APP_ID: &str = "1587999357670522942";
pub const DEFAULT_LARGE_IMAGE: &str =
    "https://raw.githubusercontent.com/aerizuu/Busted/main/launcher/public/brand/logo.png";
pub const LARGE_TEXT: &str = "Busted";
pub const IDLE_DETAILS: &str = "In Busted Launcher";
pub const PLAYING_DETAILS: &str = "Playing GTA VI With Busted";

const APP_ID_ENV: &str = "BUSTED_DISCORD_APP_ID";
const ASSET_ENV: &str = "BUSTED_DISCORD_ASSET";
const RETRY_DELAY: Duration = Duration::from_secs(5);
const MAX_FRAME_BYTES: usize = 1024 * 1024;

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ActivityState {
    Idle,
    Playing { started_unix: u64 },
}

#[derive(Debug)]
struct Shared {
    state: ActivityState,
    play_token: u64,
    shutdown: bool,
    started: bool,
}

#[derive(Debug)]
struct Inner {
    lock: Mutex<Shared>,
    wake: Condvar,
    next_token: AtomicU64,
}

/// Asynchronous Discord Rich Presence controller managed by the launcher.
#[derive(Clone, Debug)]
pub(crate) struct Client {
    inner: Option<Arc<Inner>>,
}

/// RAII guard for a single active Play session. Restores Idle presence on drop.
#[derive(Debug)]
pub(crate) struct PlayGuard {
    inner: Option<Arc<Inner>>,
    token: u64,
}

impl Client {
    /// Disabled controller for headless unit tests so tests never touch local Discord pipes.
    #[cfg(test)]
    pub(crate) fn disabled() -> Self {
        Self { inner: None }
    }

    /// Controller initialized in Idle state; call [`Self::start`] once the primary instance is verified.
    pub(crate) fn new() -> Self {
        Self {
            inner: Some(Arc::new(Inner {
                lock: Mutex::new(Shared {
                    state: ActivityState::Idle,
                    play_token: 0,
                    shutdown: false,
                    started: false,
                }),
                wake: Condvar::new(),
                next_token: AtomicU64::new(1),
            })),
        }
    }

    pub(crate) fn start(&self) {
        let Some(inner) = &self.inner else {
            return;
        };
        let Some(app_id) = resolve_app_id(env::var(APP_ID_ENV).ok().as_deref()) else {
            return;
        };
        let large_image = resolve_asset(env::var(ASSET_ENV).ok().as_deref());
        {
            let mut guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
            if guard.shutdown || guard.started {
                return;
            }
            guard.started = true;
        }
        let worker_inner = Arc::clone(inner);
        let _ = thread::Builder::new()
            .name("busted-discord-rpc".into())
            .spawn(move || worker_loop(worker_inner, app_id, large_image));
    }

    pub(crate) fn track_play(&self) -> PlayGuard {
        let Some(inner) = &self.inner else {
            return PlayGuard {
                inner: None,
                token: 0,
            };
        };
        let token = inner.next_token.fetch_add(1, Ordering::Relaxed);
        PlayGuard {
            inner: Some(Arc::clone(inner)),
            token,
        }
    }

    pub(crate) fn shutdown(&self) {
        let Some(inner) = &self.inner else {
            return;
        };
        let mut guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.shutdown = true;
        inner.wake.notify_all();
    }
}

impl PlayGuard {
    pub(crate) fn mark_running(&self) {
        let Some(inner) = &self.inner else {
            return;
        };
        let started_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
        if guard.shutdown {
            return;
        }
        guard.play_token = self.token;
        guard.state = ActivityState::Playing { started_unix };
        inner.wake.notify_all();
    }
}

impl Drop for PlayGuard {
    fn drop(&mut self) {
        let Some(inner) = &self.inner else {
            return;
        };
        let mut guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
        if guard.play_token == self.token && !guard.shutdown {
            guard.play_token = 0;
            guard.state = ActivityState::Idle;
            inner.wake.notify_all();
        }
    }
}

pub(crate) fn resolve_app_id(override_value: Option<&str>) -> Option<String> {
    match override_value.map(str::trim) {
        Some("") | None => Some(DEFAULT_APP_ID.to_owned()),
        Some(value) if value == "0" || value.eq_ignore_ascii_case("off") => None,
        Some(value) => Some(value.to_owned()),
    }
}

pub(crate) fn resolve_asset(override_value: Option<&str>) -> String {
    match override_value.map(str::trim) {
        Some(value) if !value.is_empty() => value.to_owned(),
        _ => DEFAULT_LARGE_IMAGE.to_owned(),
    }
}

pub(crate) fn encode_frame(opcode: u32, payload: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        payload.len() <= MAX_FRAME_BYTES,
        "Discord IPC frame exceeds {MAX_FRAME_BYTES} bytes"
    );
    let mut frame = Vec::with_capacity(8 + payload.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

pub(crate) fn decode_frame(reader: &mut impl Read) -> Result<(u32, Vec<u8>)> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    ensure!(
        length <= MAX_FRAME_BYTES,
        "Discord IPC response frame too large ({length} bytes)"
    );
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok((opcode, payload))
}

pub(crate) fn handshake_payload(app_id: &str) -> Value {
    json!({
        "v": 1,
        "client_id": app_id,
    })
}

pub(crate) fn activity_payload(
    state: &ActivityState,
    pid: u32,
    large_image: &str,
    nonce: u64,
) -> Value {
    let activity = match state {
        ActivityState::Idle => json!({
            "details": IDLE_DETAILS,
            "assets": {
                "large_image": large_image,
                "large_text": LARGE_TEXT,
            },
        }),
        ActivityState::Playing { started_unix } => json!({
            "details": PLAYING_DETAILS,
            "timestamps": {
                "start": started_unix,
            },
            "assets": {
                "large_image": large_image,
                "large_text": LARGE_TEXT,
            },
        }),
    };
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": activity,
        },
        "nonce": nonce.to_string(),
    })
}

pub(crate) fn clear_payload(pid: u32, nonce: u64) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
        },
        "nonce": nonce.to_string(),
    })
}

#[cfg(windows)]
fn ipc_candidate_paths() -> Vec<String> {
    (0..10)
        .map(|index| format!(r"\\.\pipe\discord-ipc-{index}"))
        .collect()
}

#[cfg(unix)]
fn ipc_candidate_paths() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(dir) = env::var_os(key) {
            let path = std::path::PathBuf::from(dir);
            dirs.push(path.clone());
            if key == "XDG_RUNTIME_DIR" {
                dirs.push(path.join("app/com.discordapp.Discord"));
                dirs.push(path.join("snap.discord"));
            }
        }
    }
    dirs.push(std::path::PathBuf::from("/tmp"));
    let mut paths = Vec::new();
    for dir in dirs {
        for index in 0..10 {
            paths.push(dir.join(format!("discord-ipc-{index}")));
        }
    }
    paths
}

#[cfg(windows)]
struct PipeStream(std::fs::File);

#[cfg(windows)]
impl Read for PipeStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

#[cfg(windows)]
impl Write for PipeStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(unix)]
type PipeStream = std::os::unix::net::UnixStream;

fn open_pipe() -> io::Result<PipeStream> {
    let mut last_error = io::Error::new(io::ErrorKind::NotFound, "No Discord IPC socket found");
    for path in ipc_candidate_paths() {
        #[cfg(windows)]
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map(PipeStream);
        #[cfg(unix)]
        let opened = {
            let stream = std::os::unix::net::UnixStream::connect(&path);
            if let Ok(sock) = &stream {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(3)));
                let _ = sock.set_write_timeout(Some(Duration::from_secs(3)));
            }
            stream
        };
        match opened {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

fn send_and_read(stream: &mut PipeStream, opcode: u32, payload: &Value) -> Result<Value> {
    let encoded = serde_json::to_vec(payload)?;
    let frame = encode_frame(opcode, &encoded)?;
    stream.write_all(&frame)?;
    stream.flush()?;

    loop {
        let (reply_opcode, reply_bytes) = decode_frame(stream)?;
        match reply_opcode {
            OP_PING => {
                let pong = encode_frame(OP_PONG, &reply_bytes)?;
                stream.write_all(&pong)?;
                stream.flush()?;
            }
            OP_CLOSE => anyhow::bail!(
                "Discord IPC closed connection: {}",
                String::from_utf8_lossy(&reply_bytes)
            ),
            OP_FRAME => {
                let value: Value = serde_json::from_slice(&reply_bytes)
                    .context("Invalid JSON frame from Discord IPC")?;
                return Ok(value);
            }
            _ => {}
        }
    }
}

fn connect_and_handshake(app_id: &str) -> Result<PipeStream> {
    let mut stream = open_pipe()?;
    let reply = send_and_read(&mut stream, OP_HANDSHAKE, &handshake_payload(app_id))?;
    if reply["evt"] == "ERROR" {
        anyhow::bail!("Discord RPC handshake error: {}", reply["data"]);
    }
    Ok(stream)
}

fn worker_loop(inner: Arc<Inner>, app_id: String, large_image: String) {
    let pid = std::process::id();
    let mut nonce: u64 = 1;
    let mut pipe: Option<PipeStream> = None;
    let mut sent_state: Option<ActivityState> = None;

    loop {
        let (desired, shutdown) = {
            let mut guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if guard.shutdown {
                    break (None, true);
                }
                if pipe.is_some() && sent_state.as_ref() == Some(&guard.state) {
                    let (next_guard, _) = inner
                        .wake
                        .wait_timeout(guard, Duration::from_secs(30))
                        .unwrap_or_else(|e| e.into_inner());
                    guard = next_guard;
                    continue;
                }
                break (Some(guard.state.clone()), false);
            }
        };

        if shutdown {
            if let Some(mut stream) = pipe.take() {
                let _ = send_and_read(&mut stream, OP_FRAME, &clear_payload(pid, nonce));
            }
            return;
        }

        let Some(state) = desired else {
            continue;
        };

        if pipe.is_none() {
            match connect_and_handshake(&app_id) {
                Ok(stream) => {
                    pipe = Some(stream);
                    sent_state = None;
                }
                Err(_) => {
                    let guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.shutdown {
                        return;
                    }
                    let _ = inner
                        .wake
                        .wait_timeout(guard, RETRY_DELAY)
                        .unwrap_or_else(|e| e.into_inner());
                    continue;
                }
            }
        }

        let Some(stream) = pipe.as_mut() else {
            continue;
        };
        let payload = activity_payload(&state, pid, &large_image, nonce);
        nonce = nonce.wrapping_add(1);
        match send_and_read(stream, OP_FRAME, &payload) {
            Ok(reply) if reply["evt"] != "ERROR" => {
                sent_state = Some(state);
            }
            Ok(_) | Err(_) => {
                pipe = None;
                sent_state = None;
                let guard = inner.lock.lock().unwrap_or_else(|e| e.into_inner());
                if guard.shutdown {
                    return;
                }
                let _ = inner
                    .wake
                    .wait_timeout(guard, RETRY_DELAY)
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_codec_encodes_little_endian_header_and_roundtrips() {
        let raw = br#"{"v":1,"client_id":"1587999357670522942"}"#;
        let frame = encode_frame(OP_HANDSHAKE, raw).unwrap();
        assert_eq!(&frame[0..4], &0u32.to_le_bytes());
        assert_eq!(&frame[4..8], &(raw.len() as u32).to_le_bytes());
        assert_eq!(&frame[8..], raw);

        let mut cursor = Cursor::new(frame);
        let (opcode, payload) = decode_frame(&mut cursor).unwrap();
        assert_eq!(opcode, OP_HANDSHAKE);
        assert_eq!(payload, raw);
    }

    #[test]
    fn frame_codec_rejects_oversized_frames() {
        let mut header = Vec::new();
        header.extend_from_slice(&OP_FRAME.to_le_bytes());
        header.extend_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
        let mut cursor = Cursor::new(header);
        assert!(decode_frame(&mut cursor).is_err());
    }

    #[test]
    fn activity_payloads_match_idle_playing_and_clear_contracts() {
        let idle = activity_payload(&ActivityState::Idle, 4242, DEFAULT_LARGE_IMAGE, 7);
        assert_eq!(idle["cmd"], "SET_ACTIVITY");
        assert_eq!(idle["args"]["pid"], 4242);
        assert_eq!(idle["args"]["activity"]["details"], "In Busted Launcher");
        assert_eq!(idle["args"]["activity"]["assets"]["large_image"], DEFAULT_LARGE_IMAGE);
        assert_eq!(idle["args"]["activity"]["assets"]["large_text"], "Busted");
        assert!(idle["args"]["activity"]["timestamps"].is_null());

        let playing = activity_payload(
            &ActivityState::Playing {
                started_unix: 1_760_000_123,
            },
            4242,
            DEFAULT_LARGE_IMAGE,
            8,
        );
        assert_eq!(
            playing["args"]["activity"]["details"],
            "Playing GTA VI With Busted"
        );
        assert_eq!(playing["args"]["activity"]["timestamps"]["start"], 1_760_000_123);
        assert_eq!(playing["args"]["activity"]["assets"]["large_image"], DEFAULT_LARGE_IMAGE);
        assert_eq!(playing["nonce"], "8");

        let cleared = clear_payload(4242, 9);
        assert_eq!(cleared["cmd"], "SET_ACTIVITY");
        assert_eq!(cleared["args"]["pid"], 4242);
        assert!(cleared["args"].get("activity").is_none());
    }

    #[test]
    fn app_id_resolution_supports_default_override_and_opt_out() {
        assert_eq!(resolve_app_id(None).as_deref(), Some(DEFAULT_APP_ID));
        assert_eq!(resolve_app_id(Some("  ")).as_deref(), Some(DEFAULT_APP_ID));
        assert_eq!(resolve_app_id(Some("123456")).as_deref(), Some("123456"));
        assert_eq!(resolve_app_id(Some("off")), None);
        assert_eq!(resolve_app_id(Some("OFF")), None);
        assert_eq!(resolve_app_id(Some("0")), None);
    }

    #[test]
    fn play_guard_transitions_and_ignores_stale_drop() {
        let client = Client::new();
        let inner = client.inner.as_ref().unwrap();
        let first = client.track_play();
        first.mark_running();
        {
            let guard = inner.lock.lock().unwrap();
            assert!(matches!(guard.state, ActivityState::Playing { .. }));
            assert_eq!(guard.play_token, first.token);
        }

        let second = client.track_play();
        second.mark_running();
        drop(first);
        {
            let guard = inner.lock.lock().unwrap();
            assert!(matches!(guard.state, ActivityState::Playing { .. }));
            assert_eq!(guard.play_token, second.token);
        }

        drop(second);
        {
            let guard = inner.lock.lock().unwrap();
            assert_eq!(guard.state, ActivityState::Idle);
            assert_eq!(guard.play_token, 0);
        }
    }

    #[test]
    #[ignore]
    fn live_discord_pipe_handshake_and_activity() {
        let mut stream = connect_and_handshake(DEFAULT_APP_ID).unwrap();
        let pid = std::process::id();
        let idle = send_and_read(
            &mut stream,
            OP_FRAME,
            &activity_payload(&ActivityState::Idle, pid, DEFAULT_LARGE_IMAGE, 1),
        )
        .unwrap();
        assert_ne!(idle["evt"], "ERROR", "Idle error: {idle}");
        let started_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let playing = send_and_read(
            &mut stream,
            OP_FRAME,
            &activity_payload(
                &ActivityState::Playing { started_unix },
                pid,
                DEFAULT_LARGE_IMAGE,
                2,
            ),
        )
        .unwrap();
        assert_ne!(playing["evt"], "ERROR", "Playing error: {playing}");
        println!("IDLE_REPLY={idle}");
        println!("PLAYING_REPLY={playing}");
        let cleared = send_and_read(&mut stream, OP_FRAME, &clear_payload(pid, 3)).unwrap();
        assert_ne!(cleared["evt"], "ERROR", "Clear error: {cleared}");
    }
}
