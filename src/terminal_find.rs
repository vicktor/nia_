// SPDX-License-Identifier: MPL-2.0
//! Find in a stable copy of retained VT history. Scanning and page construction
//! run on a worker. For a service that predates find, reconstruct the snapshot
//! from its saved ANSI output without touching the live terminal.
use crate::{encode_color, CellData, ScreenData};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::num::NonZeroU16;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc, Arc,
};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(crate) enum Request {
    Start { query: String },
    Query { query: String },
    Next,
    Previous,
    Scroll { lines: i32 },
    Poll,
    Close,
}
impl Request {
    pub fn parse(json: &str) -> Result<Self, String> {
        let request = serde_json::from_str(json).map_err(|error| error.to_string())?;
        if let Self::Start { query } | Self::Query { query } = &request {
            if query.len() > 4096 {
                return Err("Search text is too long".into());
            }
        }
        Ok(request)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    row: usize,
    column: u16,
}
#[derive(Debug, PartialEq, Eq)]
struct Match {
    start: Position,
    end: Position,
}
#[derive(Serialize)]
struct Highlight {
    row: u16,
    start: u16,
    end: u16,
    current: bool,
}
#[derive(Serialize)]
pub(crate) struct Reply {
    total: usize,
    index: usize,
    screen: ScreenData,
    highlights: Vec<Highlight>,
}

pub(crate) struct FindTask {
    commands: mpsc::Sender<(u64, Request)>,
    replies: mpsc::Receiver<Result<(u64, Reply), String>>,
    revision: Arc<AtomicU64>,
    closed: Arc<AtomicBool>,
    busy: bool,
}
impl FindTask {
    pub fn new(screen: vt100::Screen, session: String) -> std::io::Result<Self> {
        Self::spawn(session, |_| Ok(screen))
    }

    pub fn from_log(
        session: String,
        path: PathBuf,
        rows: NonZeroU16,
        cols: NonZeroU16,
        scrollback: usize,
    ) -> io::Result<Self> {
        Self::spawn(session, move |closed| {
            let mut parser = vt100::Parser::new(rows, cols, scrollback);
            let file = match OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(path)
            {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Ok(parser.screen().clone());
                }
                Err(error) => return Err(error),
            };
            let metadata = file.metadata()?;
            if !metadata.is_file() {
                return Err(io::Error::other("Terminal history is not a regular file"));
            }
            // Stop at the initial length even if the PTY keeps appending.
            let mut snapshot = file.take(metadata.len());
            let mut chunk = [0; 64 * 1024];
            while !closed.load(Ordering::Relaxed) {
                let count = snapshot.read(&mut chunk)?;
                if count == 0 {
                    break;
                }
                parser.process(&chunk[..count]);
            }
            Ok(parser.screen().clone())
        })
    }

    fn spawn(
        session: String,
        load: impl FnOnce(&AtomicBool) -> io::Result<vt100::Screen> + Send + 'static,
    ) -> io::Result<Self> {
        let (commands, inbox) = mpsc::channel();
        let (outbox, replies) = mpsc::channel();
        let revision = Arc::new(AtomicU64::new(0));
        let cancel = revision.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let worker_closed = closed.clone();
        std::thread::Builder::new()
            .name("nia-find".into())
            .spawn(move || {
                let screen = match load(&worker_closed) {
                    Ok(screen) => screen,
                    Err(_) => {
                        let _ = outbox.send(Err("Unable to read saved terminal history".into()));
                        return;
                    }
                };
                if worker_closed.load(Ordering::Relaxed) {
                    return;
                }
                let mut document = Document::new(screen, session);
                while let Ok((version, request)) = inbox.recv() {
                    if cancel.load(Ordering::Relaxed) != version {
                        continue;
                    }
                    match request {
                        Request::Query { query } => {
                            let Some(matches) = scan(&mut document.screen, &query, || {
                                cancel.load(Ordering::Relaxed) != version
                            }) else {
                                continue;
                            };
                            document.matches = matches;
                            document.selected = document.matches.len().saturating_sub(1);
                            document.reveal();
                        }
                        Request::Next => document.navigate(1),
                        Request::Previous => document.navigate(-1),
                        Request::Scroll { lines } => {
                            document.top = document
                                .top
                                .saturating_add_signed(-(lines as isize))
                                .min(document.screen.scrollback_len());
                        }
                        _ => continue,
                    }
                    if cancel.load(Ordering::Relaxed) == version
                        && outbox.send(Ok((version, document.page()))).is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            commands,
            replies,
            revision,
            closed,
            busy: false,
        })
    }
    pub fn submit(&mut self, request: Request) -> Result<(), &'static str> {
        let version = self
            .revision
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        self.commands
            .send((version, request))
            .map_err(|_| "Terminal search stopped")?;
        self.busy = true;
        Ok(())
    }
    pub fn apply(&mut self, request: Request) -> serde_json::Value {
        let request = match request {
            Request::Poll => return self.poll(),
            Request::Start { query } => Request::Query { query },
            other => other,
        };
        // A load error can arrive before the first command is sent.
        if self.submit(request).is_err() {
            return self.poll();
        }
        self.poll()
    }
    pub fn poll(&mut self) -> serde_json::Value {
        let version = self.revision.load(Ordering::Relaxed);
        loop {
            match self.replies.try_recv() {
                Ok(Ok((id, reply))) if id == version => {
                    self.busy = false;
                    return serde_json::to_value(reply).unwrap_or_default();
                }
                Ok(Err(error)) => return serde_json::json!({"error": error}),
                Ok(_) => continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return serde_json::json!({"error": "Terminal search stopped"});
                }
                Err(mpsc::TryRecvError::Empty) => return serde_json::json!({"busy": self.busy}),
            }
        }
    }
}
impl Drop for FindTask {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }
}

/// Literal, Unicode-lowercase, non-overlapping search. KMP bounds work even
/// for repetitive output. A small ring maps folded characters back to VT cells,
/// including wide/combining characters and matches across soft-wrapped rows.
fn scan(
    screen: &mut vt100::Screen,
    query: &str,
    cancelled: impl Fn() -> bool,
) -> Option<Vec<Match>> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Some(Vec::new());
    }
    let mut prefix = vec![0; needle.len()];
    for i in 1..needle.len() {
        let mut j = prefix[i - 1];
        while j > 0 && needle[i] != needle[j] {
            j = prefix[j - 1];
        }
        if needle[i] == needle[j] {
            j += 1;
        }
        prefix[i] = j;
    }
    let (height, width) = screen.size();
    let history = screen.scrollback_len();
    let total = history + usize::from(height.get());
    let mut matches = Vec::new();
    let mut positions = VecDeque::with_capacity(needle.len());
    let mut matched = 0;
    let mut top = 0;
    while top < total {
        if cancelled() {
            return None;
        }
        let page_top = top.min(history);
        screen.set_scrollback(history - page_top);
        for row in (top - page_top)..usize::from(height.get()) {
            if cancelled() {
                return None;
            }
            let wrapped = screen.row_wrapped(row as u16);
            let end = if wrapped {
                width.get()
            } else {
                (0..width.get())
                    .rev()
                    .find(|&col| {
                        screen
                            .cell(row as u16, col)
                            .is_some_and(|c| c.has_contents() || c.is_wide_continuation())
                    })
                    .map_or(0, |col| col + 1)
            };
            for col in 0..end {
                let Some(cell) = screen.cell(row as u16, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let text = cell.contents();
                let text = if text.is_empty() { " " } else { &text };
                for ch in text.chars().flat_map(char::to_lowercase) {
                    let start = Position {
                        row: page_top + row,
                        column: col,
                    };
                    let end = Position {
                        row: start.row,
                        column: col + if cell.is_wide() { 2 } else { 1 },
                    };
                    positions.push_back((start, end));
                    if positions.len() > needle.len() {
                        positions.pop_front();
                    }
                    while matched > 0 && ch != needle[matched] {
                        matched = prefix[matched - 1];
                    }
                    if ch == needle[matched] {
                        matched += 1;
                    }
                    if matched == needle.len() {
                        matches.push(Match {
                            start: positions.front().unwrap().0,
                            end,
                        });
                        matched = 0;
                    }
                }
            }
            if !wrapped {
                matched = 0;
                positions.clear();
            }
        }
        top = page_top + usize::from(height.get());
    }
    Some(matches)
}

struct Document {
    screen: vt100::Screen,
    session: String,
    matches: Vec<Match>,
    selected: usize,
    top: usize,
}
impl Document {
    fn new(screen: vt100::Screen, session: String) -> Self {
        let top = screen.scrollback_len().saturating_sub(screen.scrollback());
        Self {
            screen,
            session,
            matches: Vec::new(),
            selected: 0,
            top,
        }
    }
    fn reveal(&mut self) {
        if let Some(item) = self.matches.get(self.selected) {
            self.top = item
                .start
                .row
                .saturating_sub(usize::from(self.screen.size().0.get()) / 3)
                .min(self.screen.scrollback_len());
        }
    }
    fn navigate(&mut self, direction: isize) {
        if self.matches.is_empty() {
            return;
        }
        self.selected =
            (self.selected as isize + direction).rem_euclid(self.matches.len() as isize) as usize;
        self.reveal();
    }
    fn page(&mut self) -> Reply {
        self.screen
            .set_scrollback(self.screen.scrollback_len() - self.top);
        let (height, width) = self.screen.size();
        let cells = (0..height.get())
            .map(|r| {
                (0..width.get())
                    .map(|c| {
                        if let Some(cell) = self.screen.cell(r, c) {
                            CellData {
                                t: cell.contents().to_string(),
                                fg: encode_color(cell.fgcolor()),
                                bg: encode_color(cell.bgcolor()),
                                flags: (cell.bold() as u8)
                                    | ((cell.dim() as u8) << 1)
                                    | ((cell.italic() as u8) << 2)
                                    | ((cell.underline() as u8) << 3)
                                    | ((cell.inverse() as u8) << 4),
                                wide: cell.is_wide(),
                                continuation: cell.is_wide_continuation(),
                            }
                        } else {
                            CellData {
                                t: String::new(),
                                fg: -1,
                                bg: -1,
                                flags: 0,
                                wide: false,
                                continuation: false,
                            }
                        }
                    })
                    .collect()
            })
            .collect();
        let mut highlights = Vec::new();
        let first = self.matches.partition_point(|m| m.end.row < self.top);
        for (index, item) in self.matches.iter().enumerate().skip(first) {
            if item.start.row >= self.top + usize::from(height.get()) {
                break;
            }
            for row in item.start.row.max(self.top)
                ..=item.end.row.min(self.top + usize::from(height.get()) - 1)
            {
                highlights.push(Highlight {
                    row: (row - self.top) as u16,
                    start: if row == item.start.row {
                        item.start.column
                    } else {
                        0
                    },
                    end: if row == item.end.row {
                        item.end.column
                    } else {
                        width.get()
                    },
                    current: index == self.selected,
                });
            }
        }
        Reply {
            total: self.matches.len(),
            index: if self.matches.is_empty() {
                0
            } else {
                self.selected + 1
            },
            screen: ScreenData {
                session_id: self.session.clone(),
                cells,
                cursor_row: 0,
                cursor_col: 0,
                cursor_visible: false,
                rows: height.get(),
                cols: width.get(),
                scrollback_offset: 1,
            },
            highlights,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU16;
    use std::time::{Duration, Instant};

    fn document(text: &str, rows: u16, cols: u16, capacity: usize) -> Document {
        let mut parser = vt100::Parser::new(
            NonZeroU16::new(rows).unwrap(),
            NonZeroU16::new(cols).unwrap(),
            capacity,
        );
        parser.process(text.as_bytes());
        Document::new(parser.screen().clone(), "fixture".into())
    }
    fn find(document: &mut Document, query: &str) {
        document.matches = scan(&mut document.screen, query, || false).unwrap();
        document.selected = document.matches.len().saturating_sub(1);
        document.reveal();
    }
    #[test]
    fn counts_occurrences_in_old_history_and_current_unterminated_line() {
        let mut doc = document("Alpha alpha\r\n\r\nmiddle\r\nlast ALPHA", 2, 20, 100);
        find(&mut doc, "aLpHa");
        assert_eq!(doc.matches.len(), 3);
        assert_eq!(doc.page().index, 3);
        doc.navigate(1);
        let first = doc.page();
        assert_eq!(first.index, 1);
        assert_eq!(first.highlights.len(), 2);
        assert!(first.highlights[0].current);
        assert!(!first.highlights[1].current);
        doc.navigate(-1);
        assert_eq!(doc.page().index, 3);
        find(&mut doc, "missing");
        assert_eq!(doc.page().total, 0);
        assert_eq!(doc.page().index, 0);
        find(&mut doc, "");
        assert!(doc.matches.is_empty());
    }
    #[test]
    fn wrapped_words_keep_unicode_cell_ranges_and_ansi_styles() {
        let mut doc = document("\x1b[31;1m123界e\u{301}AbC\x1b[0m\r\nnext", 3, 6, 100);
        find(&mut doc, "界e\u{301}abc");
        assert_eq!(
            doc.matches,
            vec![Match {
                start: Position { row: 0, column: 3 },
                end: Position { row: 1, column: 3 },
            }]
        );
        let page = doc.page();
        assert_eq!(page.highlights.len(), 2);
        assert_eq!((page.highlights[0].start, page.highlights[0].end), (3, 6));
        assert_eq!(page.screen.cells[0][3].fg, 1);
        assert_eq!(page.screen.cells[0][3].flags & 1, 1);
        assert!(page.screen.cells[0][3].wide);
        assert!(page.screen.cells[0][4].continuation);
        assert_eq!(page.screen.cells[0][5].t, "e\u{301}");
        find(&mut doc, "cnext");
        assert!(
            doc.matches.is_empty(),
            "hard line breaks cannot create a word"
        );
    }
    #[test]
    fn literal_search_is_non_overlapping_and_respects_retention() {
        let mut doc = document("discard\r\nold\r\naaaa\r\n.* ÁRBOL\r\nend", 2, 20, 2);
        find(&mut doc, "discard");
        assert!(doc.matches.is_empty());
        find(&mut doc, "aa");
        assert_eq!(doc.matches.len(), 2);
        find(&mut doc, ".*");
        assert_eq!(doc.matches.len(), 1);
        find(&mut doc, "árbol");
        assert_eq!(doc.matches.len(), 1);
    }
    #[test]
    fn scan_is_cancellable_and_query_replacement_ignores_stale_replies() {
        let mut doc = document(&"noise target\r\n".repeat(5000), 24, 80, 10000);
        assert!(scan(&mut doc.screen, "target", || true).is_none());
        let mut task = FindTask::new(doc.screen, "fixture".into()).unwrap();
        task.submit(Request::Query {
            query: "noise".into(),
        })
        .unwrap();
        task.submit(Request::Query {
            query: "target".into(),
        })
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let reply = task.poll();
            if reply.get("total").is_some() {
                assert_eq!(reply["total"], 5000);
                assert_eq!(reply["highlights"][0]["start"], 6);
                break;
            }
            assert!(Instant::now() < deadline, "worker did not finish: {reply}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn live_output_and_navigation_do_not_change_each_others_state() {
        let mut parser = vt100::Parser::new(
            NonZeroU16::new(3).unwrap(),
            NonZeroU16::new(20).unwrap(),
            100,
        );
        parser.process(b"needle\r\nline\r\nneedle\r\nlast");
        parser.screen_mut().set_scrollback(1);
        let mut doc = Document::new(parser.screen().clone(), "fixture".into());
        parser.process(b" NEW needle");
        let before = parser.screen().contents_formatted();
        find(&mut doc, "needle");
        assert_eq!(doc.matches.len(), 2);
        doc.navigate(1);
        doc.page();
        assert_eq!(parser.screen().contents_formatted(), before);
        assert_eq!(parser.screen().scrollback(), 1);
    }
}
