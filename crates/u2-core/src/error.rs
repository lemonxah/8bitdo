use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no 8BitDo config interface found (is the controller plugged in / paired?)")]
    NotFound,
    #[error("permission denied on {}: install udev/70-8bitdo-u2.rules (see README) and replug the controller", .0.display())]
    Permission(PathBuf),
    #[error("no answer from controller")]
    NoAnswer,
    #[error("read failed at offset {0}")]
    ReadFailed(usize),
    #[error("write failed at offset {0}")]
    WriteFailed(usize),
    #[error("controller did not confirm the save")]
    SaveUnconfirmed,
    #[error("controller did not confirm the LED theme")]
    ThemeUnconfirmed,
    #[error("config record is {0} bytes, expected 1592")]
    RecordSize(usize),
    #[error("{path}: {message}")]
    Field { path: String, message: String },
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
