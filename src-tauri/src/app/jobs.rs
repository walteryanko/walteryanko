//! One expensive analysis/import/export at a time, with independent cancellation
//! and progress access (the project mutex may be held during an import commit).
use serde::Serialize;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};
#[derive(Clone, Default, Serialize)]
pub(super) struct Status { pub active: bool, pub operation: String, pub processed: usize, pub total: Option<usize>, pub unit: String, pub cancel_requested: bool }
#[derive(Default)]
pub(super) struct Jobs { active: AtomicBool, cancelled: AtomicBool, status: Mutex<Status> }
pub(super) struct Guard<'a>(&'a Jobs);
impl Jobs {
    pub fn begin(&self, op: &str) -> Result<Guard<'_>, String> {
        if self.active.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() { return Err("Já existe processamento em curso; aguarde ou cancele.".into()); }
        self.cancelled.store(false, Ordering::Release);
        *self.status.lock().map_err(|_| "Job indisponível")? = Status { active: true, operation: op.into(), ..Status::default() };
        Ok(Guard(self))
    }
    pub fn active(&self) -> bool { self.active.load(Ordering::Acquire) }
    pub fn cancelled(&self) -> bool { self.cancelled.load(Ordering::Acquire) }
    pub fn cancel(&self) { self.cancelled.store(true, Ordering::Release); }
    pub fn progress(&self, done: usize, total: Option<usize>, unit: &str) {
        if let Ok(mut s) = self.status.lock() { s.processed = done; s.total = total; s.unit = unit.into(); }
    }
    pub fn status(&self) -> Status {
        let mut s = self.status.lock().map(|s| s.clone()).unwrap_or_default();
        s.cancel_requested = self.cancelled(); s
    }
}
impl Drop for Guard<'_> { fn drop(&mut self) { if let Ok(mut s) = self.0.status.lock() { s.active = false; } self.0.active.store(false, Ordering::Release); } }
