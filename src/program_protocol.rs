// SPDX-License-Identifier: MPL-2.0
//! Bounded OSC 7501 status and authenticated OSC 7577 resume reports.
//! Parsed only from live output; historical replay never generates actions.
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
    Engine,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const MAX_OSC: usize = 8192;
const MAX_RECORDS: usize = 64;
pub(crate) const STATUS_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ProgramStatus {
    pub state: String,
    pub kind: Option<String>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub progress: Option<u8>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct ResumeRecord {
    pub pid: u32,
    pub time: u64,
    pub uid: u32,
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub birth: (u64, u64),
}
struct ResumeUpdate {
    pid: u32,
    time: u64,
    record: Option<ResumeRecord>,
}

#[derive(Default)]
pub(crate) struct ProgramProtocol {
    state: u8,
    buffer: Vec<u8>,
    oversized: bool,
    records: BTreeMap<String, (u64, ProgramStatus)>,
    sequence: u64,
    token: Option<String>,
    query: bool,
    pending: Option<ResumeUpdate>,
    accepted_times: BTreeMap<u32, u64>,
    pub resume: Option<ResumeRecord>,
    pub resume_dirty: bool,
    exited_at: Option<Instant>,
}

fn decode(value: &str, max: usize) -> Option<String> {
    if value.len() > max.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD
        .decode(value)
        .or_else(|_| STANDARD_NO_PAD.decode(value))
        .ok()?;
    if bytes.len() > max {
        return None;
    }
    let value = String::from_utf8(bytes).ok()?;
    (!value.chars().any(|c| c.is_control())).then_some(value)
}
fn safe_label(value: String) -> String {
    value.chars().filter(|c| !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')).collect()
}
fn id_valid(id: &str) -> bool {
    id.len() <= 128
        && id.split('/').count() <= 8
        && id.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 32
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
        })
}
pub(crate) fn allowed_argv(argv: &[String]) -> bool {
    // Keep recovery narrowly scoped to known agent conversation IDs. SSH
    // recovery keeps its existing explicit-command path, never OSC reports.
    if !matches!(
        argv.first().map(String::as_str),
        Some("claude" | "codex" | "agy" | "gemini")
    ) {
        return false;
    }
    crate::session_resume::validated_resume(&shell_words::join(argv)).is_some()
}

impl ProgramProtocol {
    pub fn new(local: bool) -> anyhow::Result<Self> {
        let token = if local && unsafe { libc::geteuid() } != 0 {
            let mut random = [0; 32];
            std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
            Some(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random))
        } else {
            None
        };
        Ok(Self {
            token,
            ..Self::default()
        })
    }
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }
    pub fn status(&self) -> Option<ProgramStatus> {
        self.records
            .iter()
            .max_by_key(|(_, (sequence, status))| {
                let rank = match status.state.as_str() {
                    "blocked" => 5,
                    "error" => 4,
                    "working" => 3,
                    "done" => 2,
                    _ => 1,
                };
                (rank, *sequence)
            })
            .map(|(id, (_, status))| {
                let mut status = status.clone();
                let mut ancestor = id.as_str();
                while status.app.is_none() && !ancestor.is_empty() {
                    ancestor = ancestor
                        .rsplit_once('/')
                        .map(|(parent, _)| parent)
                        .unwrap_or("");
                    status.app = self.records.get(ancestor).and_then(|(_, s)| s.app.clone());
                }
                status
            })
    }
    pub fn acknowledge(&mut self) {
        self.records
            .retain(|_, (_, s)| !matches!(s.state.as_str(), "done" | "error"));
    }
    pub fn prompt(&mut self) {
        self.records
            .retain(|_, (_, s)| matches!(s.state.as_str(), "done" | "error"));
    }
    pub fn take_query(&mut self) -> bool {
        std::mem::take(&mut self.query)
    }
    pub fn process(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if matches!(byte, 0x18 | 0x1a) {
                self.state = 0;
                self.buffer.clear();
                continue;
            }
            match self.state {
                0 => {
                    if byte == 27 {
                        self.state = 1;
                    }
                }
                1 => match byte {
                    b']' => {
                        self.state = 2;
                        self.buffer.clear();
                        self.oversized = false;
                    }
                    b'P' | b'_' | b'^' | b'X' => self.state = 4,
                    b'c' => {
                        self.records.clear();
                        self.state = 0;
                    }
                    27 => {}
                    _ => self.state = 0,
                },
                2 => match byte {
                    7 => self.finish(),
                    27 => self.state = 3,
                    _ => {
                        if self.buffer.len() < MAX_OSC {
                            self.buffer.push(byte);
                        } else {
                            self.oversized = true;
                        }
                    }
                },
                3 => {
                    if byte == b'\\' {
                        self.finish();
                    } else {
                        self.state = 0;
                        self.buffer.clear();
                    }
                }
                4 => {
                    if byte == 27 {
                        self.state = 5;
                    }
                }
                5 => self.state = if byte == b'\\' { 0 } else { 4 },
                _ => self.state = 0,
            }
        }
    }
    fn finish(&mut self) {
        self.state = 0;
        let bytes = std::mem::take(&mut self.buffer);
        if self.oversized {
            return;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return;
        };
        if text == "7501;?" {
            self.query = true;
        } else if let Some(body) = text.strip_prefix("7501;") {
            if bytes.len() + 4 <= 4096 {
                self.status_report(body);
            }
        } else if let Some(body) = text.strip_prefix("7577;") {
            self.resume_report(body);
        } else if text == "133;A" || text.starts_with("133;A;") {
            self.prompt();
        }
    }
    fn status_report(&mut self, body: &str) {
        let mut fields = BTreeMap::new();
        for pair in body.split(':') {
            let Some((key, value)) = pair.trim().split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            if key.len() > 16 {
                return;
            }
            if key.is_empty()
                || !key.bytes().all(|b| b.is_ascii_lowercase())
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b))
            {
                continue;
            }
            fields.insert(key, value);
        }
        let Some(&state) = fields.get("state") else {
            return;
        };
        if !matches!(
            state,
            "idle" | "working" | "done" | "blocked" | "error" | "clear"
        ) {
            return;
        }
        let id = fields.get("id").copied().unwrap_or("");
        if fields.contains_key("id") && !id_valid(id) {
            return;
        }
        let mut decoded = BTreeMap::new();
        for (key, max) in [("msg", 2048), ("title", 192)] {
            if let Some(value) = fields.get(key) {
                let Some(value) = decode(value, max) else {
                    return;
                };
                decoded.insert(key, safe_label(value));
            }
        }
        if fields.get("app").is_some_and(|s| s.len() > 32) {
            return;
        }
        if state == "clear" {
            self.records.retain(|key, _| {
                !(id.is_empty() || key == id || key.starts_with(&format!("{id}/")))
            });
            return;
        }
        let app = fields
            .get("app")
            .filter(|s| id_valid(s) && !s.contains('/'))
            .map(|s| s.to_string());
        let kind = fields
            .get("kind")
            .filter(|s| state == "blocked" && matches!(**s, "permission" | "question" | "auth"))
            .map(|s| s.to_string());
        let progress = fields
            .get("progress")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|p| *p <= 100 && matches!(state, "working" | "blocked"));
        self.sequence = self.sequence.wrapping_add(1);
        if self.records.len() >= MAX_RECORDS && !self.records.contains_key(id) {
            if let Some(old) = self
                .records
                .iter()
                .min_by_key(|(_, v)| v.0)
                .map(|(k, _)| k.clone())
            {
                self.records.remove(&old);
            }
        }
        self.records.insert(
            id.into(),
            (
                self.sequence,
                ProgramStatus {
                    state: state.into(),
                    kind,
                    app,
                    title: decoded.remove("title"),
                    message: decoded.remove("msg"),
                    progress,
                },
            ),
        );
    }
    fn resume_report(&mut self, body: &str) {
        let Some(token) = &self.token else { return };
        let Some((signed, mac)) = body.rsplit_once(":mac=") else {
            return;
        };
        if mac.len() != 64 || !mac.bytes().all(|b| b.is_ascii_hexdigit()) {
            return;
        }
        let expected = format!(
            "{:x}",
            Sha256::digest(format!("{signed}:{token}").as_bytes())
        );
        if expected
            .bytes()
            .zip(mac.bytes().map(|b| b.to_ascii_lowercase()))
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            != 0
        {
            return;
        }
        let mut fields = BTreeMap::new();
        let mut malformed = false;
        for pair in signed.split(':') {
            let Some((key, value)) = pair.split_once('=') else {
                malformed = true;
                continue;
            };
            if key.is_empty()
                || key.len() > 16
                || !key.bytes().all(|b| b.is_ascii_lowercase())
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b))
                || fields.insert(key, value).is_some()
            {
                malformed = true;
            }
        }
        let Some(pid) = fields
            .get("pid")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|p| *p > 0 && *p <= i32::MAX as u32)
        else {
            return;
        };
        let Some(time) = fields.get("time").and_then(|s| s.parse::<u64>().ok()) else {
            return;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if now.abs_diff(time) > 60
            || self
                .resume
                .as_ref()
                .is_some_and(|r| r.pid == pid && time < r.time)
            || self
                .pending
                .as_ref()
                .is_some_and(|r| r.pid == pid && time < r.time)
        {
            return;
        }
        if self
            .accepted_times
            .get(&pid)
            .is_some_and(|last| time < *last)
        {
            return;
        }
        if self.accepted_times.len() >= 64 && !self.accepted_times.contains_key(&pid) {
            self.accepted_times
                .retain(|_, last| now.abs_diff(*last) <= 60);
            if self.accepted_times.len() >= 64 {
                return;
            }
        }
        self.accepted_times.insert(pid, time);
        let record = (|| {
            if malformed
                || fields.contains_key("clear")
                || fields.get("need").is_some_and(|needs| {
                    needs.split(',').any(|key| {
                        !matches!(
                            key,
                            "pid" | "time" | "argv" | "cwd" | "clear" | "need" | "mac"
                        )
                    })
                })
            {
                return None;
            }
            let argv = fields
                .get("argv")?
                .split(',')
                .map(|s| decode(s, 2048))
                .collect::<Option<Vec<_>>>()?;
            if !allowed_argv(&argv) {
                return None;
            }
            let cwd = match fields.get("cwd") {
                Some(value) => {
                    let value = decode(value, 4096)?;
                    if !std::path::Path::new(&value).is_absolute() {
                        return None;
                    }
                    Some(value)
                }
                None => None,
            };
            Some(ResumeRecord {
                pid,
                time,
                uid: unsafe { libc::geteuid() },
                argv,
                cwd,
                birth: (0, 0),
            })
        })();
        self.pending = Some(ResumeUpdate { pid, time, record });
    }
    pub fn maintain(&mut self, root: Option<u32>) {
        if let Some(update) = self.pending.take() {
            if let Some(mut record) = update.record {
                if let Some(birth) =
                    crate::session_activity::resume_owner(record.pid, root, &record.argv[0])
                {
                    record.birth = birth;
                    self.resume = Some(record);
                    self.resume_dirty = true;
                    self.exited_at = None;
                } else if self.resume.as_ref().is_some_and(|r| r.pid == update.pid) {
                    self.resume = None;
                    self.resume_dirty = true;
                }
            } else if self
                .resume
                .as_ref()
                .is_some_and(|r| r.pid == update.pid && update.time >= r.time)
            {
                self.resume = None;
                self.resume_dirty = true;
            }
        }
        if let Some(record) = &self.resume {
            if crate::session_activity::resume_owner(record.pid, root, &record.argv[0])
                == Some(record.birth)
            {
                self.exited_at = None;
            } else if self
                .exited_at
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                >= 2
            {
                self.resume = None;
                self.resume_dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_status_query_and_lifecycle() {
        let mut p = ProgramProtocol::default();
        for byte in b"\x1b]7501;?\x1b\\\x1b]7501;state=blocked:kind=permission:msg=QXByb2Jhcg==\x07"
        {
            p.process(&[*byte]);
        }
        assert!(p.take_query());
        assert!(!p.take_query());
        let status = p.status().unwrap();
        assert_eq!(status.state, "blocked");
        assert_eq!(status.message.as_deref(), Some("Aprobar"));
        p.process(b"\x1b]133;A\x07");
        assert!(p.status().is_none());
        p.process(b"\x1b]7501;state=done\x07\x1b]133;A\x07");
        assert_eq!(p.status().unwrap().state, "done");
        p.acknowledge();
        assert!(p.status().is_none());
    }
    #[test]
    fn malformed_oversized_and_nested_strings_cannot_change_status() {
        let mut p = ProgramProtocol::default();
        p.process(b"\x1b]7501;state=working\x07");
        for text in [
            "\x1b]7501;state=error:msg=Cg==\x07".into(),
            format!("\x1b]7501;state=error:msg={}\x07", "A".repeat(9000)),
            "\x1bP\x1b]7501;state=error\x07\x1b\\".into(),
        ] {
            p.process(text.as_bytes());
            assert_eq!(p.status().unwrap().state, "working");
        }
        assert!(p.buffer.len() <= MAX_OSC);
    }
    #[test]
    fn child_records_are_bounded_and_clear_by_subtree() {
        let mut p = ProgramProtocol::default();
        for n in 0..100 {
            p.process(format!("\x1b]7501;id=tasks/{n}:state=working\x07").as_bytes());
        }
        assert_eq!(p.records.len(), 64);
        p.process(b"\x1b]7501;id=tasks:state=clear\x07");
        assert!(p.records.is_empty());
    }
    #[test]
    fn resume_requires_authentication_freshness_and_literal_allowlisted_argv() {
        let mut p = ProgramProtocol {
            token: Some("unique-test-token-for-this-terminal".into()),
            ..Default::default()
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let signed = format!(
            "pid=123:time={now}:argv={},{},{}",
            STANDARD.encode("codex"),
            STANDARD.encode("resume"),
            STANDARD.encode("12345678-abcd")
        );
        let mac = format!(
            "{:x}",
            Sha256::digest(format!("{signed}:{}", p.token().unwrap()))
        );
        p.process(format!("\x1b]7577;{signed}:mac={}\x07", "0".repeat(64)).as_bytes());
        assert!(p.pending.is_none());
        p.process(format!("\x1b]7577;{signed}:mac={mac}\x07").as_bytes());
        assert_eq!(
            p.pending.take().unwrap().record.unwrap().argv[2],
            "12345678-abcd"
        );
        let stale = signed.replace(&now.to_string(), "1");
        let mac = format!(
            "{:x}",
            Sha256::digest(format!("{stale}:{}", p.token().unwrap()))
        );
        p.process(format!("\x1b]7577;{stale}:mac={mac}\x07").as_bytes());
        assert!(p.pending.is_none());
        assert!(!allowed_argv(&[
            "sh".into(),
            "-c".into(),
            "echo unsafe".into()
        ]));
        assert!(!allowed_argv(&[
            "codex".into(),
            "resume".into(),
            "$(touch file)".into()
        ]));
    }

    #[test]
    fn status_inherits_app_and_cannot_clear_resume_with_unauthenticated_sequences() {
        let mut p = ProgramProtocol::default();
        p.process(b"\x1b]7501;state=working:app=builder\x07\x1b]7501;id=tests:state=blocked:kind=question\x07");
        assert_eq!(p.status().unwrap().app.as_deref(), Some("builder"));
        p.resume = Some(ResumeRecord {
            pid: 123,
            time: 1,
            uid: 501,
            argv: vec!["codex".into(), "resume".into(), "test-1234".into()],
            cwd: None,
            birth: (1, 0),
        });
        p.process(b"\x1bc\x1b]133;A\x07\x1b[?1049h\x1b[2J");
        assert!(p.status().is_none());
        assert!(p.resume.is_some());
        assert!(!p.resume_dirty);
    }

    #[test]
    fn authenticated_clear_does_not_allow_older_reports_to_restore_the_record() {
        let mut p = ProgramProtocol {
            token: Some("unique-test-token-for-this-terminal".into()),
            ..Default::default()
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let report = |body: String| {
            let mac = format!(
                "{:x}",
                Sha256::digest(format!("{body}:unique-test-token-for-this-terminal"))
            );
            format!("\x1b]7577;{body}:mac={mac}\x07")
        };
        p.process(report(format!("pid=123:time={now}:clear=1")).as_bytes());
        assert!(p.pending.take().is_some());
        p.process(
            report(format!(
                "pid=123:time={}:argv=Y29kZXg=,cmVzdW1l,dGVzdC0xMjM0",
                now - 1
            ))
            .as_bytes(),
        );
        assert!(p.pending.is_none());
    }
}
