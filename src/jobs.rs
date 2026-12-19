//! Bounded background work. Native pools sleep on a condition variable.
//! Zero-worker pools and Wasm targets run explicitly via [`JobPool::pump`].
//!
//! ```
//! use schwartz::jobs::JobPool;
//!
//! let pool = JobPool::with_budget(0, 8, 1024)?;
//! let mut ticket = pool.submit_bytes(3, 64, |stop| {
//!     if stop.is_cancelled() { return Vec::new(); }
//!     vec![5_u8; 64]
//! })?;
//! assert!(ticket.try_take().is_none());
//! assert_eq!(pool.pump(1), 1);
//! assert_eq!(ticket.try_take().unwrap()?.len(), 64);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
#![forbid(unsafe_code)]

use std::{
    cmp::Reverse,
    collections::BTreeMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, TryRecvError},
        Arc, Mutex, Weak,
    },
};

#[cfg(not(target_arch = "wasm32"))]
use std::{sync::Condvar, thread};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobError {
    InvalidLimits,
    Spawn(std::io::ErrorKind),
    Closed,
    Full,
    ByteLimit,
    Cancelled,
    Panicked,
    Consumed,
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidLimits => "invalid job pool limits",
            Self::Spawn(kind) => return write!(f, "worker creation failed ({kind})"),
            Self::Closed => "job pool is closed",
            Self::Full => "job count limit reached",
            Self::ByteLimit => "job reservation exceeds available bytes",
            Self::Cancelled => "job cancelled",
            Self::Panicked => "job panicked",
            Self::Consumed => "result already taken",
        })
    }
}
impl std::error::Error for JobError {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JobStats {
    pub workers: usize,
    pub queued: usize,
    pub running: usize,
    /// All occupied slots, including results awaiting collection.
    pub reserved: usize,
    pub bytes: usize,
    pub completed: u64,
    pub cancelled: u64,
    pub panicked: u64,
    pub rejected: u64,
    pub closed: bool,
}

/// A read-only cooperative stop request. Poll between chunks of long tasks.
#[derive(Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn request(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }
}

// Highest priority first, FIFO within a priority. Ordered removal makes
// cancelling a queued task independent of the number of cancelled predecessors.
type Key = (Reverse<i32>, u64);
struct Task {
    cancel: Cancellation,
    run: Box<dyn FnOnce(&Shared) + Send>,
}

#[derive(Default)]
struct State {
    next: u64,
    queue: BTreeMap<Key, Task>,
    active: BTreeMap<u64, Cancellation>,
    stats: JobStats,
}

impl State {
    fn take(&mut self) -> Option<Task> {
        let ((_, id), task) = self.queue.pop_first()?;
        self.active.insert(id, task.cancel.clone());
        Some(task)
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    #[cfg(not(target_arch = "wasm32"))]
    ready: Condvar,
}

// This permit moves with a successful result, so not polling completed work
// cannot grow the number or declared size of live jobs without bound.
struct Permit {
    pool: Weak<Shared>,
    bytes: usize,
}

impl Drop for Permit {
    fn drop(&mut self) {
        if let Some(shared) = self.pool.upgrade() {
            let mut state = shared.state.lock().unwrap();
            state.stats.reserved -= 1;
            state.stats.bytes -= self.bytes;
        }
    }
}

type Message<T> = Result<(T, Permit), JobError>;

/// Single-use, typed result. Dropping an unfinished handle requests cancellation.
#[must_use = "retain the handle to collect the result or keep the job running"]
pub struct Job<T> {
    key: Key,
    pool: Weak<Shared>,
    receiver: Option<Receiver<Message<T>>>,
}

impl<T> Job<T> {
    /// Returns true on the first successful cancellation request. Pending tasks
    /// release their slot immediately. Running tasks release it when they exit.
    pub fn cancel(&self) -> bool {
        let Some(pool) = self.pool.upgrade() else {
            return false;
        };
        let mut state = pool.state.lock().unwrap();
        if let Some(task) = state.queue.remove(&self.key) {
            state.stats.cancelled += 1;
            // Captures, including the permit, may lock the pool on destruction.
            drop(state);
            drop(task);
            true
        } else {
            state
                .active
                .get(&self.key.1)
                .is_some_and(Cancellation::request)
        }
    }

    /// Non-blocking polling for a frame loop. Returns `None` before completion
    /// and after the single result has been taken.
    pub fn try_take(&mut self) -> Option<Result<T, JobError>> {
        let result = match self.receiver.as_ref()?.try_recv() {
            Ok(message) => message.map(|(result, _)| result),
            Err(TryRecvError::Disconnected) => Err(JobError::Cancelled),
            Err(TryRecvError::Empty) => return None,
        };
        self.receiver = None;
        Some(result)
    }

    /// Block a native caller. A manual pool needs a separate caller pumping it.
    /// Avoid waiting on a worker that must itself execute the queued job.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(mut self) -> Result<T, JobError> {
        self.receiver
            .take()
            .ok_or(JobError::Consumed)?
            .recv()
            .map_err(|_| JobError::Cancelled)?
            .map(|(value, _)| value)
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        if self.receiver.is_some() {
            self.cancel();
        }
    }
}

/// A priority queue with bounded live work. Jobs do not need a common output
/// type. Submission never waits for a slot. Larger priorities start first.
pub struct JobPool {
    shared: Arc<Shared>,
    capacity: usize,
    byte_limit: usize,
    #[cfg(not(target_arch = "wasm32"))]
    workers: Vec<thread::JoinHandle<()>>,
}

impl JobPool {
    /// Limit outstanding work by count. For large assets also budget bytes
    /// with [`Self::with_budget`] and [`Self::submit_bytes`].
    pub fn new(workers: usize, capacity: usize) -> Result<Self, JobError> {
        Self::with_budget(workers, capacity, usize::MAX)
    }

    /// Up to 64 workers, at least one slot. Wasm uses manual pumping regardless
    /// of the requested worker count. Native callers can also request zero.
    pub fn with_budget(workers: usize, capacity: usize, bytes: usize) -> Result<Self, JobError> {
        if workers > 64 || capacity == 0 || bytes == 0 {
            return Err(JobError::InvalidLimits);
        }
        let pool = Self {
            shared: Arc::default(),
            capacity,
            byte_limit: bytes,
            #[cfg(not(target_arch = "wasm32"))]
            workers: Vec::new(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        let pool = {
            let mut pool = pool;
            for i in 0..workers {
                let shared = pool.shared.clone();
                let handle = thread::Builder::new()
                    .name(format!("schwartz-{i}"))
                    .spawn(move || worker(shared))
                    .map_err(|e| JobError::Spawn(e.kind()))?;
                pool.workers.push(handle);
            }
            pool.shared.state.lock().unwrap().stats.workers = workers;
            pool
        };
        Ok(pool)
    }

    pub fn stats(&self) -> JobStats {
        let state = self.shared.state.lock().unwrap();
        JobStats {
            queued: state.queue.len(),
            running: state.active.len(),
            ..state.stats
        }
    }

    pub fn submit<T, F>(&self, priority: i32, work: F) -> Result<Job<T>, JobError>
    where
        F: FnOnce(Cancellation) -> T + Send + 'static,
        T: Send + 'static,
    {
        self.submit_bytes(priority, 0, work)
    }

    /// Reserve a caller-supplied estimate of peak bytes, including returned
    /// data. This is admission control, not an allocator or a memory sandbox.
    pub fn submit_bytes<T, F>(
        &self,
        priority: i32,
        bytes: usize,
        work: F,
    ) -> Result<Job<T>, JobError>
    where
        F: FnOnce(Cancellation) -> T + Send + 'static,
        T: Send + 'static,
    {
        let mut state = self.shared.state.lock().unwrap();
        let failure = if state.stats.closed {
            Some(JobError::Closed)
        } else if state.stats.reserved >= self.capacity || state.next == u64::MAX {
            Some(JobError::Full)
        } else if bytes > self.byte_limit - state.stats.bytes {
            Some(JobError::ByteLimit)
        } else {
            None
        };
        if let Some(error) = failure {
            state.stats.rejected += 1;
            return Err(error);
        }
        let id = state.next;
        let key = (Reverse(priority), id);
        state.next += 1;
        state.stats.reserved += 1;
        state.stats.bytes += bytes;
        let (sender, receiver) = sync_channel(1);
        let pool = Arc::downgrade(&self.shared);
        let permit = Permit {
            pool: pool.clone(),
            bytes,
        };
        let stop = Cancellation::default();
        let task = Task {
            cancel: stop.clone(),
            run: Box::new(move |shared| {
                let outcome = (!stop.is_cancelled())
                    .then(|| catch_unwind(AssertUnwindSafe(|| work(stop.clone()))));
                // Serialize publication with requests to cancel. No user
                // callback or destructor runs while the state is locked.
                let cancelled = {
                    let mut state = shared.state.lock().unwrap();
                    state.active.remove(&id);
                    let cancelled = stop.is_cancelled();
                    if cancelled {
                        state.stats.cancelled += 1;
                    } else if matches!(outcome, Some(Ok(_))) {
                        state.stats.completed += 1;
                    } else {
                        state.stats.panicked += 1;
                    }
                    cancelled
                };
                if cancelled {
                    drop(outcome);
                    drop(permit);
                    let _ = sender.send(Err(JobError::Cancelled));
                } else if let Some(Ok(result)) = outcome {
                    let _ = sender.send(Ok((result, permit)));
                } else {
                    drop(permit);
                    let _ = sender.send(Err(JobError::Panicked));
                }
            }),
        };
        state.queue.insert(key, task);
        drop(state);
        #[cfg(not(target_arch = "wasm32"))]
        self.shared.ready.notify_one();
        Ok(Job {
            key,
            pool,
            receiver: Some(receiver),
        })
    }

    /// Run up to `limit` complete callbacks on the caller in manual mode.
    /// Returns zero for threaded pools. Keep individual callbacks short.
    pub fn pump(&self, limit: usize) -> usize {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.workers.is_empty() {
            return 0;
        }
        let mut ran = 0;
        while ran < limit {
            let Some(task) = self.shared.state.lock().unwrap().take() else {
                break;
            };
            (task.run)(&self.shared);
            ran += 1;
        }
        ran
    }

    /// Reject new work, discard queued callbacks, signal running tasks and
    /// join native workers. A callback ignoring cancellation can delay shutdown.
    pub fn shutdown(&mut self) {
        let pending = {
            let mut state = self.shared.state.lock().unwrap();
            state.stats.closed = true;
            for token in state.active.values() {
                token.request();
            }
            state.stats.cancelled += state.queue.len() as u64;
            std::mem::take(&mut state.queue)
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.shared.ready.notify_all();
        drop(pending);
        #[cfg(not(target_arch = "wasm32"))]
        {
            for worker in self.workers.drain(..) {
                if worker.thread().id() != thread::current().id() {
                    let _ = worker.join();
                }
            }
            self.shared.state.lock().unwrap().stats.workers = 0;
        }
    }
}

impl Drop for JobPool {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn worker(shared: Arc<Shared>) {
    loop {
        let task = {
            let mut state = shared.state.lock().unwrap();
            while state.queue.is_empty() && !state.stats.closed {
                state = shared.ready.wait(state).unwrap();
            }
            let Some(task) = state.take() else { return };
            task
        };
        (task.run)(&shared);
    }
}

#[cfg(test)]
mod tests;
