use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("library database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("could not find ffmpeg (looked next to the app and on PATH)")]
    FfmpegMissing,
    #[error("ffmpeg failed on {file}: {detail}")]
    Ffmpeg { file: PathBuf, detail: String },
    #[error("copy of {0} did not verify: the copy differs from the camera's file")]
    VerifyFailed(PathBuf),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
