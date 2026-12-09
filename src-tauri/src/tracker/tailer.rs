use crate::tracker::parser::{parse_line_timestamp, EventKind, LogEvent, Matchers};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[cfg(target_os = "windows")]
use std::os::windows::fs::OpenOptionsExt;

pub struct FileCursor {
    pub offset: u64,
    pub line_num: u64,
    pub created: SystemTime,
    pub last_ts_raw: Option<[u8; 23]>,
    pub tail: Vec<u8>,
}

pub struct ReaderSession {
    pub session_dir: String,
    cached_session_path: Option<PathBuf>,
    last_session_scan: Option<Instant>,
    pub cursors: HashMap<String, FileCursor>,
    pub events: Vec<LogEvent>,
    pub seen_keys: HashSet<String>,
}

impl Default for ReaderSession {
    fn default() -> Self {
        Self::new()
    }
}

impl ReaderSession {
    pub fn new() -> Self {
        Self {
            session_dir: String::new(),
            cached_session_path: None,
            last_session_scan: None,
            cursors: HashMap::new(),
            events: Vec::new(),
            seen_keys: HashSet::new(),
        }
    }

    pub fn reset(&mut self) {
        self.cached_session_path = None;
        self.last_session_scan = None;
        self.cursors.clear();
        self.events.clear();
        self.seen_keys.clear();
    }

    pub fn prune_before(&mut self, cutoff: NaiveDateTime) {
        let before_len = self.events.len();
        self.events.retain(|ev| ev.time >= cutoff);
        if self.events.len() < before_len {
            self.seen_keys = self.events.iter().map(|ev| ev.key.clone()).collect();
        }
    }
}

pub struct PollReadResult {
    pub changed: bool,
    pub caught_up: bool,
    pub session_switched: bool,
}

pub struct LogTailer {
    session_re: Regex,
    log_file_re: Regex,
    matchers: Matchers,
}

impl Default for LogTailer {
    fn default() -> Self {
        Self::new()
    }
}

impl LogTailer {
    pub fn new() -> Self {
        Self {
            session_re: Regex::new(
                r"^log_(\d{4})\.(\d{2})\.(\d{2})_(\d{1,2})-(\d{2})-(\d{2})_",
            )
            .unwrap(),
            log_file_re: Regex::new(
                r"(?i)(?:^|[ _])(application|aiData|backend|output)(?:_\d+)?\.log$",
            )
            .unwrap(),
            matchers: Matchers::new(),
        }
    }

    pub fn poll_session(&self, base_logs: &Path, reader: &mut ReaderSession) -> PollReadResult {
        let need_scan = reader.cached_session_path.as_ref().is_none_or(|p| !p.is_dir())
            || reader
                .last_session_scan
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(5));

        if need_scan {
            reader.last_session_scan = Some(Instant::now());
            let found = find_latest_session_dir(base_logs, &self.session_re);
            if found != reader.cached_session_path {
                reader.cached_session_path = found;
            }
        }

        let Some(session_path) = reader.cached_session_path.clone() else {
            return PollReadResult {
                changed: false,
                caught_up: true,
                session_switched: false,
            };
        };

        let mut session_switched = false;
        let session_str = session_path.to_string_lossy().to_string();
        if session_str != reader.session_dir {
            reader.reset();
            reader.cached_session_path = Some(session_path.clone());
            reader.last_session_scan = Some(Instant::now());
            reader.session_dir = session_str.clone();
            session_switched = true;
        }

        let Ok(dir_entries) = fs::read_dir(&session_path) else {
            return PollReadResult {
                changed: false,
                caught_up: true,
                session_switched,
            };
        };

        let mut files: Vec<PathBuf> = dir_entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| self.log_file_re.is_match(n))
            })
            .collect();
        files.sort_by_key(|p| (log_file_priority(p), p.clone()));

        let has_canonical = files.iter().any(|p| {
            p.file_name()
                .and_then(|x| x.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("aidata"))
        }) && files.iter().any(|p| {
            p.file_name()
                .and_then(|x| x.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("application"))
        });

        let need_replay = files.iter().any(|f| {
            let key = f.to_string_lossy().to_string();
            let Some(cur) = reader.cursors.get(&key) else {
                return false;
            };
            let Ok(meta) = fs::metadata(f) else {
                return false;
            };
            let created = meta.created().unwrap_or(SystemTime::UNIX_EPOCH);
            meta.len() < cur.offset || created != cur.created
        });

        if need_replay {
            reader.reset();
            reader.cached_session_path = Some(session_path);
            reader.last_session_scan = Some(Instant::now());
            reader.session_dir = session_str;
            session_switched = true;
        }

        let mut changed = false;
        let mut caught_up = true;
        let mut budget: usize = 8 * 1024 * 1024;

        for file_path in &files {
            let file_key = file_path.to_string_lossy().to_string();
            let Ok(meta) = fs::metadata(file_path) else {
                continue;
            };
            let created = meta.created().unwrap_or(SystemTime::UNIX_EPOCH);
            let file_len = meta.len();

            let cursor = reader
                .cursors
                .entry(file_key.clone())
                .or_insert_with(|| FileCursor {
                    offset: 0,
                    line_num: 0,
                    created,
                    last_ts_raw: None,
                    tail: Vec::new(),
                });

            if file_len <= cursor.offset {
                continue;
            }
            if budget == 0 {
                caught_up = false;
                continue;
            }

            let Ok(mut file) = open_shared_read(file_path) else {
                continue;
            };
            if file.seek(SeekFrom::Start(cursor.offset)).is_err() {
                continue;
            }

            let to_read = ((file_len - cursor.offset) as usize).min(budget);
            let mut chunk = vec![0u8; to_read];
            let Ok(read_n) = file.read(&mut chunk) else {
                continue;
            };
            if read_n == 0 {
                continue;
            }

            chunk.truncate(read_n);
            budget -= read_n;
            cursor.offset += read_n as u64;
            if cursor.offset < file_len {
                caught_up = false;
            }

            cursor.tail.extend_from_slice(&chunk);
            let Some(last_nl) = cursor.tail.iter().rposition(|&b| b == b'\n') else {
                if cursor.tail.len() > 2_000_000 {
                    cursor.tail.clear();
                }
                continue;
            };

            let complete_bytes = cursor.tail.drain(..=last_nl).collect::<Vec<u8>>();
            let text = String::from_utf8_lossy(&complete_bytes);

            let fname_lower = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let time_only = has_canonical && fname_lower.contains("output");

            for raw_line in text.split('\n') {
                cursor.line_num += 1;
                let line = raw_line.trim_end_matches('\r');
                let bytes = line.as_bytes();
                if bytes.len() >= 23
                    && bytes[4] == b'-'
                    && bytes[10] == b' '
                    && let Ok(arr) = bytes[..23].try_into()
                {
                    cursor.last_ts_raw = Some(arr);
                }

                let btr_fallback = if line.contains("BtrReadyToDepartureEvent") {
                    cursor
                        .last_ts_raw
                        .as_ref()
                        .and_then(|b| std::str::from_utf8(b).ok())
                        .and_then(parse_line_timestamp)
                } else {
                    None
                };

                if let Some(ev) = self.matchers.parse_line(
                    line,
                    &file_key,
                    cursor.line_num,
                    time_only,
                    btr_fallback,
                ) {
                    let affects_snapshot = !matches!(ev.kind, EventKind::Hit);
                    if reader.seen_keys.insert(ev.key.clone()) {
                        reader.events.push(ev);
                        if affects_snapshot {
                            changed = true;
                        }
                    }
                }
            }
        }

        PollReadResult {
            changed,
            caught_up,
            session_switched,
        }
    }
}

fn session_time(dir: &Path, re: &Regex) -> Option<NaiveDateTime> {
    let name = dir.file_name()?.to_str()?;
    let cap = re.captures(name)?;
    let y: i32 = cap[1].parse().ok()?;
    let m: u32 = cap[2].parse().ok()?;
    let d: u32 = cap[3].parse().ok()?;
    let hh: u32 = cap[4].parse().ok()?;
    let mm: u32 = cap[5].parse().ok()?;
    let ss: u32 = cap[6].parse().ok()?;
    let date = NaiveDate::from_ymd_opt(y, m, d)?;
    let time = NaiveTime::from_hms_opt(hh, mm, ss)?;
    Some(NaiveDateTime::new(date, time))
}

fn open_shared_read(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(target_os = "windows")]
    opts.share_mode(0x0000_0001 | 0x0000_0002 | 0x0000_0004);
    opts.open(path)
}

fn find_latest_session_dir(logs_dir: &Path, session_re: &Regex) -> Option<PathBuf> {
    let entries = fs::read_dir(logs_dir).ok()?;
    let mut best_session: Option<(NaiveDateTime, PathBuf)> = None;
    let mut has_direct_logs = false;

    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(st) = session_time(&p, session_re)
                && best_session.as_ref().is_none_or(|(bt, _)| st > *bt)
            {
                best_session = Some((st, p));
            }
        } else if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("log") {
            has_direct_logs = true;
        }
    }

    if let Some((_, dir)) = best_session {
        return Some(dir);
    }
    if has_direct_logs {
        return Some(logs_dir.to_path_buf());
    }
    let mut latest_mtime: Option<(SystemTime, PathBuf)> = None;
    if let Ok(entries2) = fs::read_dir(logs_dir) {
        for entry in entries2.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let t = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if latest_mtime.as_ref().is_none_or(|(bt, _)| t > *bt) {
                    latest_mtime = Some((t, p));
                }
            }
        }
    }
    latest_mtime.map(|(_, p)| p)
}

fn log_file_priority(path: &Path) -> u8 {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.contains("application") {
        0
    } else if name.contains("backend") {
        1
    } else if name.contains("output") {
        2
    } else {
        3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_session_dir_timestamp() {
        let re = Regex::new(r"^log_(\d{4})\.(\d{2})\.(\d{2})_(\d{1,2})-(\d{2})-(\d{2})_").unwrap();
        let parsed = session_time(Path::new("log_2026.12.08_21-05-30_0.16.1.0"), &re).unwrap();
        assert_eq!(parsed.to_string(), "2026-12-08 21:05:30");
    }

    #[test]
    fn prioritizes_control_logs_before_aidata() {
        let app = Path::new("2026.12.08_application.log");
        let back = Path::new("2026.12.08_backend.log");
        let out = Path::new("2026.12.08_output.log");
        let ai = Path::new("2026.12.08_aiData.log");
        assert!(log_file_priority(app) < log_file_priority(back));
        assert!(log_file_priority(back) < log_file_priority(out));
        assert!(log_file_priority(out) < log_file_priority(ai));
    }
}