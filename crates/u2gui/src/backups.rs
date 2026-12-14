use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use u2_core::protocol::CFG_SIZE;

pub struct Backup {
    pub path: PathBuf,
    pub label: String,
}

pub fn dir() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("u2ctl")
        .join("backups")
}

pub fn save(data: &[u8]) -> io::Result<PathBuf> {
    let dir = dir();
    fs::create_dir_all(&dir)?;
    let stamp = local_time(SystemTime::now())
        .replace(' ', "_")
        .replace(':', "-");
    let mut path = dir.join(format!("{stamp}.bin"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stamp}-{n}.bin"));
        n += 1;
    }
    fs::write(&path, data)?;
    Ok(path)
}

pub fn list() -> Vec<Backup> {
    let Ok(entries) = fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, Backup)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            if path.extension()? != "bin" || meta.len() != CFG_SIZE as u64 {
                return None;
            }
            let when = meta.modified().ok()?;
            Some((
                when,
                Backup {
                    label: local_time(when),
                    path,
                },
            ))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|(_, b)| b).collect()
}

pub fn local_time(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return secs.to_string();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}
