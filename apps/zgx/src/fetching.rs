//! A model on its way to this computer. It outlives the window that asked for it: the next one takes up its progress.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use serde_json::Value as Json;

pub(crate) struct Fetching {
    /// What the window that began it said of it.
    pub about: Json,
    cancel: AtomicBool,
    bytes: AtomicU64,
    done: Mutex<Option<Result<(), String>>>,
}
impl Fetching {
    pub fn new(about: Json) -> Self {
        Self {
            about,
            cancel: AtomicBool::new(false),
            bytes: AtomicU64::new(0),
            done: Mutex::new(None),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    pub fn progress(&self, bytes: u64) {
        self.bytes.store(bytes, Ordering::Release);
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Acquire)
    }
    pub fn finish(&self, result: Result<(), String>) {
        *self.done.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
    }
    pub fn done(&self) -> Option<Result<(), String>> {
        self.done.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// One at a time, whatever the window.
pub(crate) struct Slot(Mutex<Option<Arc<Fetching>>>);
impl Slot {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }
    /// The one under way.
    pub fn running(&self) -> Option<Arc<Fetching>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .filter(|job| job.done().is_none())
    }
    /// None when one is under way already.
    pub fn start(
        &self,
        about: Json,
        work: impl FnOnce(&AtomicBool, &dyn Fn(u64)) -> Result<(), String> + Send + 'static,
        then: impl FnOnce() + Send + 'static,
    ) -> Option<Arc<Fetching>> {
        let mut held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().is_some_and(|job| job.done().is_none()) {
            return None;
        }
        let job = Arc::new(Fetching::new(about));
        *held = Some(job.clone());
        let given = job.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                work(&job.cancel, &|n| job.progress(n))
            }))
            .unwrap_or_else(|_| Err("The download stopped".into()));
            job.finish(result);
            then();
        });
        Some(given)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_download_is_taken_up_by_the_next_window_and_is_alone() {
        static SLOT: Slot = Slot::new();
        let (go, wait) = mpsc::channel::<()>();
        let (ended, end) = mpsc::channel::<()>();
        let first = SLOT.start(
            serde_json::json!({ "id": "a" }),
            move |cancel, progress| {
                progress(7);
                wait.recv().unwrap();
                assert!(
                    !cancel.load(Ordering::Acquire),
                    "a closed window cancels nothing"
                );
                Ok(())
            },
            move || ended.send(()).unwrap(),
        );
        drop(first.expect("the first one"));
        let next = SLOT.running().expect("still under way");
        assert_eq!(next.about["id"], "a");
        assert!(SLOT.start(Json::Null, |_, _| Ok(()), || {}).is_none());
        go.send(()).unwrap();
        end.recv().unwrap();
        assert_eq!((next.bytes(), next.done()), (7, Some(Ok(()))));
        assert!(SLOT.running().is_none());
    }
}
