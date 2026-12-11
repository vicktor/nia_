// SPDX-License-Identifier: MPL-2.0
//! C bridge: preserve the existing ABI while moving session ownership out of
//! the app. In development harnesses without a helper, use the embedded core.
use crate::session_service::Client;
use crate::terminal_find::{FindTask, Request as FindRequest};
use anyhow::{Context, Result};
use serde_json::Value;
use std::{
    collections::HashMap,
    ffi::{c_char, CString},
    num::NonZeroU16,
    os::raw::c_int,
    ptr,
};
enum Backend {
    Embedded(*mut crate::NiaCore),
    Service(Client),
}
pub struct CoreHandle {
    backend: Backend,
    error: String,
    // Set only when the connected service does not implement nia_find.
    legacy_find: Option<HashMap<String, FindTask>>,
    scrollback_lines: usize,
}
impl CoreHandle {
    fn call(&mut self, method: &str, args: Vec<Value>) -> Result<Vec<u8>> {
        let Backend::Service(client) = &mut self.backend else {
            unreachable!()
        };
        match client.call(method, args) {
            Ok((bytes, error)) if error.is_empty() => {
                self.error.clear();
                Ok(bytes)
            }
            Ok((_, error)) => {
                self.error = error.clone();
                anyhow::bail!(error)
            }
            Err(error) => {
                self.error =
                    format!("Session service disconnected: {error}. Reopen nia_ to reconnect.");
                anyhow::bail!(self.error.clone())
            }
        }
    }
}
#[no_mangle]
pub extern "C" fn nia_core_new() -> *mut CoreHandle {
    let helper = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("nia-session-service")));
    let backend = if let Some(helper) = helper.filter(|p| p.is_file()) {
        match Client::start_or_connect(&helper) {
            Ok(client) => Backend::Service(client),
            Err(e) => {
                eprintln!("Nia session service unavailable: {e:#}");
                return ptr::null_mut();
            }
        }
    } else {
        let core = crate::nia_core_new();
        if core.is_null() {
            return ptr::null_mut();
        }
        Backend::Embedded(core)
    };
    Box::into_raw(Box::new(CoreHandle {
        backend,
        error: String::new(),
        legacy_find: None,
        scrollback_lines: 10000,
    }))
}
#[no_mangle]
pub unsafe extern "C" fn nia_core_free(p: *mut CoreHandle) {
    if p.is_null() {
        return;
    }
    let handle = Box::from_raw(p);
    if let Backend::Embedded(core) = handle.backend {
        crate::nia_core_free(core);
    }
    // Dropping a service connection releases ownership, never its terminals.
}
#[no_mangle]
pub unsafe extern "C" fn nia_last_error(p: *mut CoreHandle) -> *mut c_char {
    let Some(h) = p.as_mut() else {
        return crate::to_c("Nia core unavailable");
    };
    if let Backend::Embedded(core) = &h.backend {
        return crate::nia_last_error(*core);
    }
    crate::to_c(&h.error)
}

/// A window no longer displays this session; keep the PTY, release its writer.
#[no_mangle]
pub unsafe extern "C" fn nia_release_session(p: *mut CoreHandle, name: *const c_char) -> c_int {
    let Some(handle) = p.as_mut() else {
        return -1;
    };
    if matches!(handle.backend, Backend::Embedded(_)) {
        if let Backend::Embedded(core) = &handle.backend {
            if let Ok(name) = crate::text_arg(name) {
                (**core).find_tasks.remove(name);
            }
        }
        return 0;
    }
    let Ok(name) = crate::text_arg(name) else {
        return -1;
    };
    if let Some(tasks) = &mut handle.legacy_find {
        tasks.remove(name);
    }
    match handle.call("nia_release_session", vec![name.into()]) {
        Ok(_) => 0,
        Err(_) => -1,
    }
}
fn arg<T: serde::de::DeserializeOwned>(args: &[Value], index: usize) -> Result<T> {
    Ok(serde_json::from_value(
        args.get(index).context("Missing service argument")?.clone(),
    )?)
}
fn c_arg(args: &[Value], index: usize) -> Result<CString> {
    Ok(CString::new(arg::<String>(args, index)?)?)
}
// Keep the opaque ABI identical for embedded test harnesses and IPC clients.
// This small macro only converts arguments/results; all behavior stays in core.
trait RpcArgument {
    unsafe fn rpc_argument(self) -> Result<Value>;
}
impl RpcArgument for *const c_char {
    unsafe fn rpc_argument(self) -> Result<Value> {
        Ok(crate::text_arg(self).map_err(anyhow::Error::msg)?.into())
    }
}
macro_rules! numeric_argument {
    ($($kind:ty),*) => { $(impl RpcArgument for $kind {
        unsafe fn rpc_argument(self) -> Result<Value> { Ok(self.into()) }
    })* };
}
numeric_argument!(u16, u32, i32, i64);
impl CoreHandle {
    fn request(&mut self, method: &str, args: Result<Vec<Value>>) -> Result<Vec<u8>> {
        match args {
            Ok(args) => self.call(method, args),
            Err(error) => {
                self.error = error.to_string();
                Err(error)
            }
        }
    }
}
macro_rules! int_bridge {
    ($name:ident($($arg:ident: $kind:ty),*)) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name(p: *mut CoreHandle, $($arg: $kind),*) -> c_int {
            let Some(handle) = p.as_mut() else { return -1; };
            if let Backend::Embedded(core) = &handle.backend { return crate::$name(*core, $($arg),*); }
            let args = (|| -> Result<Vec<Value>> { Ok(vec![$($arg.rpc_argument()?),*]) })();
            match handle.request(stringify!($name), args) {
                Ok(bytes) => i32::from_le_bytes(bytes.try_into().unwrap_or((-1i32).to_le_bytes())),
                Err(_) => -1,
            }
        }
    };
}
macro_rules! text_bridge {
    ($name:ident($($arg:ident: $kind:ty),*)) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name(p: *mut CoreHandle, $($arg: $kind),*) -> *mut c_char {
            let Some(handle) = p.as_mut() else { return crate::to_c("null"); };
            if let Backend::Embedded(core) = &handle.backend { return crate::$name(*core, $($arg),*); }
            let args = (|| -> Result<Vec<Value>> { Ok(vec![$($arg.rpc_argument()?),*]) })();
            match handle.request(stringify!($name), args) {
                Ok(bytes) => crate::to_c(&String::from_utf8_lossy(&bytes)),
                Err(_) => crate::to_c("null"),
            }
        }
    };
}

int_bridge!(nia_reload_sessions());

text_bridge!(nia_take_ai_queries());

text_bridge!(nia_take_exit_requests());

int_bridge!(nia_confirm_exit(name: *const c_char));

text_bridge!(nia_command_marks(session: *const c_char));

impl CoreHandle {
    fn find(&mut self, session: &str, payload: &str) -> Result<Vec<u8>> {
        if self.legacy_find.is_none() {
            match self.call("nia_find", vec![session.into(), payload.into()]) {
                Ok(bytes) => return Ok(bytes),
                Err(error) if self.error != "Unknown session service method" => return Err(error),
                Err(_) => self.legacy_find = Some(HashMap::new()),
            }
        }
        self.error.clear();
        let request = FindRequest::parse(payload).map_err(anyhow::Error::msg)?;
        if matches!(request, FindRequest::Start { .. }) {
            // Ask the old service for the grid size using its existing read-only
            // snapshot API. Keep using the same service for all PTY operations.
            let frame = self.call("nia_screen_snapshot", vec![session.into(), 0.into()])?;
            let (rows, cols) = legacy_snapshot_size(&frame)?;
            let root = crate::storage::Store::base_dir()?;
            let path = crate::storage::Store::session_log_path(&root, session);
            let task =
                FindTask::from_log(session.to_owned(), path, rows, cols, self.scrollback_lines)?;
            if let Some(tasks) = &mut self.legacy_find {
                tasks.insert(session.to_owned(), task);
            }
        }
        let reply = if let Some(tasks) = &mut self.legacy_find {
            if matches!(request, FindRequest::Close) {
                tasks.remove(session);
                serde_json::json!({"busy": false})
            } else {
                tasks
                    .get_mut(session)
                    .context("Terminal search is closed")?
                    .apply(request)
            }
        } else {
            anyhow::bail!("Terminal search is closed");
        };
        Ok(serde_json::to_vec(&reply)?)
    }
}

fn legacy_snapshot_size(frame: &[u8]) -> Result<(NonZeroU16, NonZeroU16)> {
    anyhow::ensure!(
        frame.len() >= 32 && frame.starts_with(b"NIA1"),
        "Session not running"
    );
    let rows = NonZeroU16::new(u16::from_le_bytes([frame[12], frame[13]]))
        .context("Invalid terminal size")?;
    let cols = NonZeroU16::new(u16::from_le_bytes([frame[14], frame[15]]))
        .context("Invalid terminal size")?;
    anyhow::ensure!(
        usize::from(rows.get()) * usize::from(cols.get()) <= 1_000_000,
        "Invalid terminal size"
    );
    Ok((rows, cols))
}

#[no_mangle]
pub unsafe extern "C" fn nia_find(
    p: *mut CoreHandle,
    session: *const c_char,
    request: *const c_char,
) -> *mut c_char {
    let Some(handle) = p.as_mut() else {
        return crate::to_c("null");
    };
    if let Backend::Embedded(core) = &handle.backend {
        return crate::nia_find(*core, session, request);
    }
    let result = (|| {
        let session = crate::text_arg(session).map_err(anyhow::Error::msg)?;
        let request = crate::text_arg(request).map_err(anyhow::Error::msg)?;
        handle.find(session, request)
    })();
    match result {
        Ok(bytes) => crate::to_c(&String::from_utf8_lossy(&bytes)),
        Err(error) => crate::json(&serde_json::json!({"error": error.to_string()})),
    }
}

text_bridge!(nia_sessions());

text_bridge!(nia_workspace_layout());

int_bridge!(nia_save_workspace_layout(layout: *const c_char));

text_bridge!(nia_window_workspace(window_id: *const c_char));

int_bridge!(nia_save_window_workspace(window_id: *const c_char, layout: *const c_char));

int_bridge!(nia_rename_session(session_id: *const c_char, new_title: *const c_char));

int_bridge!(nia_move_session(source: *const c_char, target: *const c_char));

int_bridge!(nia_move_session_relative(source: *const c_char, target: *const c_char, after: c_int));

int_bridge!(nia_create_session(name: *const c_char));

int_bridge!(nia_create_remote_session(name: *const c_char, ssh_host: *const c_char));

int_bridge!(nia_open_session(name: *const c_char));

int_bridge!(nia_reconnect_remote_session(name: *const c_char));

int_bridge!(nia_dismiss_session(name: *const c_char));

int_bridge!(nia_archive_session(name: *const c_char));

#[no_mangle]
pub unsafe extern "C" fn nia_send(
    p: *mut CoreHandle,
    name: *const c_char,
    data: *const u8,
    len: usize,
) -> c_int {
    let Some(h) = p.as_mut() else {
        return -1;
    };
    if let Backend::Embedded(core) = &h.backend {
        return crate::nia_send(*core, name, data, len);
    }
    let args: Result<Vec<Value>> = (|| {
        if len > 1024 * 1024 || (data.is_null() && len > 0) {
            anyhow::bail!("Invalid input size");
        }
        let bytes = if len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(data, len)
        };
        Ok(vec![
            crate::text_arg(name).map_err(anyhow::Error::msg)?.into(),
            serde_json::to_value(bytes)?,
        ])
    })();
    match args {
        Ok(args) => match h.call("nia_send", args) {
            Ok(bytes) => i32::from_le_bytes(bytes.try_into().unwrap_or((-1i32).to_le_bytes())),
            Err(_) => -1,
        },
        Err(e) => {
            h.error = e.to_string();
            -1
        }
    }
}

int_bridge!(nia_resize_fast(name: *const c_char, rows: u16, cols: u16));

int_bridge!(nia_reflow(_name: *const c_char));

int_bridge!(nia_resize(name: *const c_char, rows: u16, cols: u16));

#[no_mangle]
pub unsafe extern "C" fn nia_poll(p: *mut CoreHandle) -> () {
    let Some(h) = p.as_mut() else {
        return ();
    };
    if let Backend::Embedded(core) = &h.backend {
        return crate::nia_poll(*core);
    }
    ()
}

#[no_mangle]
pub unsafe extern "C" fn nia_maintain(p: *mut CoreHandle) -> c_int {
    let Some(h) = p.as_mut() else {
        return -1;
    };
    if let Backend::Embedded(core) = &h.backend {
        return crate::nia_maintain(*core);
    }
    match h.call("nia_maintain", vec![]) {
        Ok(bytes) => i32::from_le_bytes(bytes.try_into().unwrap_or((-1i32).to_le_bytes())),
        Err(_) => -1,
    }
}

int_bridge!(nia_flush_pending());

text_bridge!(nia_screen(name: *const c_char));

#[no_mangle]
pub unsafe extern "C" fn nia_screen_snapshot(
    p: *mut CoreHandle,
    name: *const c_char,
    known_revision: u64,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return ptr::null_mut();
    }
    *out_len = 0;
    let Some(h) = p.as_mut() else {
        return ptr::null_mut();
    };
    if let Backend::Embedded(core) = &h.backend {
        return crate::nia_screen_snapshot(*core, name, known_revision, out_len);
    }
    let args: Result<Vec<Value>> = (|| {
        Ok(vec![
            crate::text_arg(name).map_err(anyhow::Error::msg)?.into(),
            known_revision.into(),
        ])
    })();
    match args {
        Ok(args) => match h.call("nia_screen_snapshot", args) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    ptr::null_mut()
                } else {
                    *out_len = bytes.len();
                    Box::into_raw(bytes.into_boxed_slice()) as *mut u8
                }
            }
            Err(_) => ptr::null_mut(),
        },
        Err(e) => {
            h.error = e.to_string();
            ptr::null_mut()
        }
    }
}

int_bridge!(nia_set_session_color(name: *const c_char, color: *const c_char));

#[no_mangle]
pub unsafe extern "C" fn nia_set_scrollback_limit(p: *mut CoreHandle, lines: u32) -> c_int {
    let Some(handle) = p.as_mut() else {
        return -1;
    };
    if let Backend::Embedded(core) = &handle.backend {
        return crate::nia_set_scrollback_limit(*core, lines);
    }
    let status = match handle.call("nia_set_scrollback_limit", vec![lines.into()]) {
        Ok(bytes) => i32::from_le_bytes(bytes.try_into().unwrap_or((-1i32).to_le_bytes())),
        Err(_) => -1,
    };
    if status == 0 {
        handle.scrollback_lines = lines as usize;
    }
    status
}

int_bridge!(nia_jump_to_command(session: *const c_char, command_id: i64));

int_bridge!(nia_scroll_at(name: *const c_char, delta: i32, row: u16, col: u16));

int_bridge!(nia_scroll(name: *const c_char, delta: i32));

pub(crate) unsafe fn dispatch_local(
    core: *mut crate::NiaCore,
    method: &str,
    args: &[Value],
) -> Result<Vec<u8>> {
    match method {
        "nia_find" => {
            let session = c_arg(args, 0)?;
            let request = c_arg(args, 1)?;
            let result = crate::nia_find(core, session.as_ptr(), request.as_ptr());
            Ok(CString::from_raw(result).into_bytes())
        }
        "nia_reload_sessions" => {
            let result = crate::nia_reload_sessions(core);
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_take_ai_queries" => {
            let result = crate::nia_take_ai_queries(core);
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_take_exit_requests" => {
            let result = crate::nia_take_exit_requests(core);
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_confirm_exit" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_confirm_exit(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_command_marks" => {
            let session = c_arg(args, 0)?;
            let result = crate::nia_command_marks(core, session.as_ptr());
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_sessions" => {
            let result = crate::nia_sessions(core);
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_workspace_layout" => {
            let result = crate::nia_workspace_layout(core);
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_save_workspace_layout" => {
            let layout = c_arg(args, 0)?;
            let result = crate::nia_save_workspace_layout(core, layout.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_window_workspace" => {
            let window_id = c_arg(args, 0)?;
            let result = crate::nia_window_workspace(core, window_id.as_ptr());
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_save_window_workspace" => {
            let window_id = c_arg(args, 0)?;
            let layout = c_arg(args, 1)?;
            let result =
                crate::nia_save_window_workspace(core, window_id.as_ptr(), layout.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_rename_session" => {
            let session_id = c_arg(args, 0)?;
            let new_title = c_arg(args, 1)?;
            let result = crate::nia_rename_session(core, session_id.as_ptr(), new_title.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_move_session" => {
            let source = c_arg(args, 0)?;
            let target = c_arg(args, 1)?;
            let result = crate::nia_move_session(core, source.as_ptr(), target.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_move_session_relative" => {
            let source = c_arg(args, 0)?;
            let target = c_arg(args, 1)?;
            let result = crate::nia_move_session_relative(
                core,
                source.as_ptr(),
                target.as_ptr(),
                arg::<c_int>(args, 2)?,
            );
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_create_session" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_create_session(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_create_remote_session" => {
            let name = c_arg(args, 0)?;
            let ssh_host = c_arg(args, 1)?;
            let result = crate::nia_create_remote_session(core, name.as_ptr(), ssh_host.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_open_session" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_open_session(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_reconnect_remote_session" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_reconnect_remote_session(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_dismiss_session" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_dismiss_session(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_archive_session" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_archive_session(core, name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_send" => {
            let name = c_arg(args, 0)?;
            let bytes: Vec<u8> = arg(args, 1)?;
            anyhow::ensure!(bytes.len() <= 1024 * 1024, "Input too large");
            let result = crate::nia_send(core, name.as_ptr(), bytes.as_ptr(), bytes.len());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_resize_fast" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_resize_fast(
                core,
                name.as_ptr(),
                arg::<u16>(args, 1)?,
                arg::<u16>(args, 2)?,
            );
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_reflow" => {
            let _name = c_arg(args, 0)?;
            let result = crate::nia_reflow(core, _name.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_resize" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_resize(
                core,
                name.as_ptr(),
                arg::<u16>(args, 1)?,
                arg::<u16>(args, 2)?,
            );
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_poll" => {
            crate::nia_poll(core);
            Ok(Vec::new())
        }
        "nia_maintain" => {
            let result = crate::nia_maintain(core);
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_flush_pending" => {
            let result = crate::nia_flush_pending(core);
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_screen" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_screen(core, name.as_ptr());
            Ok(if result.is_null() {
                Vec::new()
            } else {
                CString::from_raw(result).into_bytes()
            })
        }
        "nia_screen_snapshot" => {
            let name = c_arg(args, 0)?;
            let mut len = 0;
            let data = crate::nia_screen_snapshot(core, name.as_ptr(), arg(args, 1)?, &mut len);
            let bytes = if data.is_null() {
                Vec::new()
            } else {
                let bytes = std::slice::from_raw_parts(data, len).to_vec();
                crate::nia_snapshot_free(data, len);
                bytes
            };
            Ok(bytes)
        }
        "nia_set_session_color" => {
            let name = c_arg(args, 0)?;
            let color = c_arg(args, 1)?;
            let result = crate::nia_set_session_color(core, name.as_ptr(), color.as_ptr());
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_set_scrollback_limit" => {
            let result = crate::nia_set_scrollback_limit(core, arg::<u32>(args, 0)?);
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_jump_to_command" => {
            let session = c_arg(args, 0)?;
            let result = crate::nia_jump_to_command(core, session.as_ptr(), arg::<i64>(args, 1)?);
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_scroll_at" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_scroll_at(
                core,
                name.as_ptr(),
                arg::<i32>(args, 1)?,
                arg::<u16>(args, 2)?,
                arg::<u16>(args, 3)?,
            );
            Ok(result.to_le_bytes().to_vec())
        }
        "nia_scroll" => {
            let name = c_arg(args, 0)?;
            let result = crate::nia_scroll(core, name.as_ptr(), arg::<i32>(args, 1)?);
            Ok(result.to_le_bytes().to_vec())
        }
        _ => anyhow::bail!("Unknown session service method"),
    }
}
