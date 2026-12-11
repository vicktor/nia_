// SPDX-License-Identifier: MPL-2.0
//! Private, same-user session service. Only this process owns the PTYs.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

pub(crate) const PROTOCOL: u32 = 1;
const MAX_REQUEST: usize = 8 * 1024 * 1024;
const MAX_RESPONSE: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub(crate) struct Request {
    pub method: String,
    pub args: Vec<serde_json::Value>,
}

pub(crate) fn socket_path() -> Result<PathBuf> {
    let root = crate::storage::Store::base_dir()?;
    let hash = format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()));
    // macOS Unix socket paths have a very small length limit. A private,
    // owner-checked directory under /tmp avoids long home/container paths.
    let dir = PathBuf::from(format!(
        "/tmp/nia-{}-{}",
        unsafe { libc::geteuid() },
        &hash[..16]
    ));
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    let meta = fs::symlink_metadata(&dir)?;
    anyhow::ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
        "Unsafe session service directory"
    );
    Ok(dir.join("core.sock"))
}

fn same_user(stream: &UnixStream) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let (mut uid, mut gid) = (0, 0);
        anyhow::ensure!(
            unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) } == 0
                && uid == unsafe { libc::geteuid() },
            "Session service peer belongs to another user"
        );
    }
    Ok(())
}

fn read_frame(stream: &mut UnixStream, limit: usize) -> Result<Vec<u8>> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    anyhow::ensure!(length <= limit, "Session service frame exceeds limit");
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}
fn write_frame(stream: &mut UnixStream, bytes: &[u8]) -> Result<()> {
    anyhow::ensure!(
        bytes.len() <= MAX_RESPONSE,
        "Session service reply exceeds limit"
    );
    stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
    stream.write_all(bytes)?;
    Ok(())
}

pub(crate) struct Client {
    stream: UnixStream,
}
impl Client {
    pub fn connect(path: &Path) -> Result<Self> {
        let stream = UnixStream::connect(path)?;
        same_user(&stream)?;
        stream.set_read_timeout(Some(Duration::from_secs(6)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut client = Self { stream };
        let (reply, error) = client.call("hello", vec![PROTOCOL.into()])?;
        anyhow::ensure!(
            error.is_empty() && reply == PROTOCOL.to_le_bytes(),
            "Incompatible session service: {error}"
        );
        Ok(client)
    }
    pub fn start_or_connect(helper: &Path) -> Result<Self> {
        let path = socket_path()?;
        if let Ok(client) = Self::connect(&path) {
            return Ok(client);
        }
        let mut command = std::process::Command::new(helper);
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().context("Start nia session service")?;
        // Reap the helper if it loses the startup lock race; a winning helper
        // outlives this client and the waiter thread simply ends with the app.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(client) = Self::connect(&path) {
                return Ok(client);
            }
            if Instant::now() >= deadline {
                bail!("The nia session service did not become ready");
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    pub fn call(
        &mut self,
        method: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<(Vec<u8>, String)> {
        let request = serde_json::to_vec(&Request {
            method: method.into(),
            args,
        })?;
        anyhow::ensure!(
            request.len() <= MAX_REQUEST,
            "Session request exceeds limit"
        );
        let result = (|| {
            write_frame(&mut self.stream, &request)?;
            let reply = read_frame(&mut self.stream, MAX_RESPONSE)?;
            anyhow::ensure!(reply.len() >= 4, "Incomplete session service reply");
            let length = u32::from_le_bytes(reply[..4].try_into()?) as usize;
            anyhow::ensure!(length <= reply.len() - 4, "Invalid session service reply");
            Ok((
                reply[4 + length..].to_vec(),
                String::from_utf8(reply[4..4 + length].to_vec())?,
            ))
        })();
        // A timed-out reply can never be mistaken for the next request.
        if result.is_err() {
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
        }
        result
    }
}

enum Event {
    Call(u64, Request, mpsc::SyncSender<Vec<u8>>),
    Disconnected(u64),
}
fn reply(body: Vec<u8>, error: &str) -> Vec<u8> {
    let mut result = (error.len() as u32).to_le_bytes().to_vec();
    result.extend_from_slice(error.as_bytes());
    result.extend(body);
    result
}

pub fn run() -> Result<()> {
    let path = socket_path()?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path.with_extension("lock"))?;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Ok(());
    }
    if path.exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let (tx, rx) = mpsc::sync_channel(8);
    let count = Arc::new(AtomicUsize::new(0));
    let connections = Arc::clone(&count);
    std::thread::spawn(move || {
        for (index, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { break };
            if same_user(&stream).is_err() || connections.load(Ordering::Relaxed) >= 16 {
                continue;
            }
            connections.fetch_add(1, Ordering::Relaxed);
            let count = Arc::clone(&connections);
            let tx = tx.clone();
            let id = index as u64 + 1;
            std::thread::spawn(move || {
                let _ = stream.set_write_timeout(Some(Duration::from_secs(6)));
                let mut authenticated = false;
                while let Ok(bytes) = read_frame(&mut stream, MAX_REQUEST) {
                    let Ok(request) = serde_json::from_slice::<Request>(&bytes) else {
                        break;
                    };
                    if !authenticated
                        && (request.method != "hello"
                            || request.args != vec![serde_json::json!(PROTOCOL)])
                    {
                        break;
                    }
                    authenticated = true;
                    let (send, receive) = mpsc::sync_channel(1);
                    if tx.send(Event::Call(id, request, send)).is_err() {
                        break;
                    }
                    let Ok(bytes) = receive.recv() else { break };
                    if write_frame(&mut stream, &bytes).is_err() {
                        break;
                    }
                }
                let _ = tx.send(Event::Disconnected(id));
                count.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    let core = crate::nia_core_new();
    anyhow::ensure!(
        !core.is_null(),
        "Session service storage initialization failed"
    );
    let mut owners = HashMap::<String, u64>::new();
    let mut maintenance = Instant::now();
    let mut idle = Instant::now();
    let mut background_error = None;
    loop {
        unsafe {
            let engine = &mut *core;
            engine.last_error.clear();
            engine.refresh();
            if !engine.last_error.is_empty() {
                background_error = Some(engine.last_error.clone());
            }
        }
        if maintenance.elapsed() >= Duration::from_millis(500) {
            unsafe {
                if let Err(error) = (*core).maintain_sessions(None) {
                    background_error = Some(error);
                }
            }
            maintenance = Instant::now();
        }
        match rx.recv_timeout(Duration::from_millis(8)) {
            Ok(Event::Disconnected(id)) => owners.retain(|session, owner| {
                if *owner == id {
                    unsafe {
                        (*core).find_tasks.remove(session);
                    }
                }
                *owner != id
            }),
            Ok(Event::Call(id, request, send)) => {
                if request.method == "nia_maintain" {
                    if let Some(error) = background_error.take() {
                        let _ = send.send(reply((-1i32).to_le_bytes().to_vec(), &error));
                        continue;
                    }
                }
                let result = dispatch(core, &mut owners, id, request);
                let _ = send.send(match result {
                    Ok(bytes) => bytes,
                    Err(e) => reply(Vec::new(), &e.to_string()),
                });
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if unsafe { (*core).live.is_empty() } && count.load(Ordering::Relaxed) == 0 {
            if idle.elapsed() > Duration::from_secs(60) {
                break;
            }
        } else {
            idle = Instant::now();
        }
    }
    unsafe {
        crate::nia_core_free(core);
    }
    let _ = fs::remove_file(path);
    Ok(())
}

fn dispatch(
    core: *mut crate::NiaCore,
    owners: &mut HashMap<String, u64>,
    client: u64,
    request: Request,
) -> Result<Vec<u8>> {
    if request.method == "hello" {
        return Ok(reply(PROTOCOL.to_le_bytes().to_vec(), ""));
    }
    let guarded = matches!(
        request.method.as_str(),
        "nia_open_session"
            | "nia_create_session"
            | "nia_create_remote_session"
            | "nia_send"
            | "nia_resize"
            | "nia_resize_fast"
            | "nia_scroll"
            | "nia_scroll_at"
            | "nia_reflow"
            | "nia_archive_session"
            | "nia_dismiss_session"
            | "nia_reconnect_remote_session"
            | "nia_confirm_exit"
            | "nia_jump_to_command"
            | "nia_find"
    );
    let session = request
        .args
        .first()
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_owned();
    if request.method == "nia_release_session" {
        if owners.get(&session) == Some(&client) {
            owners.remove(&session);
            unsafe {
                (*core).find_tasks.remove(&session);
            }
        }
        return Ok(reply(0i32.to_le_bytes().to_vec(), ""));
    }
    // SwiftUI can remove the find bar after its tab has already been released.
    // A stale close must neither reclaim that session nor cancel a new owner's
    // search. All other find actions require the existing terminal ownership.
    if request.method == "nia_find" && owners.get(&session) != Some(&client) {
        let close = request
            .args
            .get(1)
            .and_then(|v| v.as_str())
            .and_then(|s| serde_json::from_str::<crate::terminal_find::Request>(s).ok())
            .is_some_and(|r| matches!(r, crate::terminal_find::Request::Close));
        if close {
            return Ok(reply(br#"{"busy":false}"#.to_vec(), ""));
        }
    }
    if guarded && owners.get(&session).is_some_and(|owner| *owner != client) {
        bail!("This session is in use by another nia_ instance");
    }
    if request.method == "nia_find" && !owners.contains_key(&session) {
        bail!("Open this session before searching its terminal history");
    }
    unsafe {
        (*core).last_error.clear();
    }
    let body = if request.method == "nia_take_ai_queries" {
        let mut own = Vec::new();
        unsafe {
            (*core).ai_queries.retain(|q| {
                if owners.get(&q.session_id) == Some(&client) {
                    own.push(
                        serde_json::json!({"session_id": q.session_id, "question": q.question}),
                    );
                    false
                } else {
                    true
                }
            });
        }
        serde_json::to_vec(&own)?
    } else if request.method == "nia_take_exit_requests" {
        let mut own = Vec::new();
        unsafe {
            (*core).exit_requests.retain(|id| {
                if owners.get(id) == Some(&client) {
                    own.push(id.clone());
                    false
                } else {
                    true
                }
            });
        }
        serde_json::to_vec(&own)?
    } else {
        unsafe { crate::core_client::dispatch_local(core, &request.method, &request.args)? }
    };
    let error = unsafe { &(*core).last_error };
    if guarded && error.is_empty() {
        if request.method == "nia_archive_session" || request.method == "nia_dismiss_session" {
            owners.remove(&session);
        } else if request.method != "nia_find" {
            owners.insert(session, client);
        }
    }
    Ok(reply(body, error))
}
