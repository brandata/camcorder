//! Progress reporting shared by every long-running job.

use serde::Serialize;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

/// One update from a running job. Serialised as-is to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    /// A new stage started ("Importing", "Converting", …) with `total` items.
    Stage { name: String, total: usize },
    /// Overall progress within the current stage, 0.0–1.0, plus what is happening now.
    Progress { done: usize, total: usize, fraction: f64, label: String },
    /// Something the user should see but that did not stop the job.
    Warning { message: String },
    /// Plain log line.
    Log { message: String },
}

pub type Reporter<'a> = dyn Fn(Event) + Send + Sync + 'a;

/// Cooperative cancellation flag shared between UI and workers.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst)
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    pub fn check(&self) -> crate::Result<()> {
        if self.is_cancelled() {
            Err(crate::Error::Cancelled)
        } else {
            Ok(())
        }
    }
}
