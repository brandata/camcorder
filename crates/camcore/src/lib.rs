//! camcore — everything the app does, with no user interface.
//!
//! The Tauri app (and any future CLI) is a thin shell over these modules:
//!
//! * [`formats`]  — which cameras we understand and how to read their clip times
//! * [`detect`]   — find a plugged-in camera among mounted drives
//! * [`import`]   — verified copy from the card into the library
//! * [`convert`]  — deinterlace + vintage date/time stamp → MP4
//! * [`stamp`]    — stamp styles (data, not code: add a preset to add a look)
//! * [`join`]     — join clips (a day or a named group) into one video
//! * [`delete`]   — move clips to the system Trash; imports then skip them
//! * [`backup`]   — mirror the library to another folder; is the backup drive here?
//! * [`check`]    — re-read every original against its import fingerprint; repair from backup
//! * [`library`]  — the self-contained library folder and its SQLite catalog

pub mod backup;
pub mod check;
pub mod copy;
pub mod convert;
pub mod delete;
pub mod detect;
pub mod error;
pub mod events;
pub mod ffmpeg;
pub mod formats;
pub mod import;
pub mod join;
pub mod library;
pub mod stamp;

pub use error::{Error, Result};
pub use events::{Cancel, Event, Reporter};
