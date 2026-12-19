use super::*;

#[test]
fn rejects_bad_limits_and_closed_submission() {
    assert!(matches!(JobPool::new(0, 0), Err(JobError::InvalidLimits)));
    assert!(matches!(JobPool::new(65, 1), Err(JobError::InvalidLimits)));
    assert!(matches!(
        JobPool::with_budget(0, 1, 0),
        Err(JobError::InvalidLimits)
    ));
    let mut pool = JobPool::new(0, 3).unwrap();
    pool.shutdown();
    pool.shutdown();
    assert!(matches!(pool.submit(0, |_| 5), Err(JobError::Closed)));
    assert_eq!(pool.stats().rejected, 1);
    assert!(pool.stats().closed);
}

#[test]
fn manual_priority_is_fifo_with_ties_and_typed_results() {
    let pool = JobPool::new(0, 4).unwrap();
    let mut lower = pool.submit(i32::MIN, |_| false).unwrap();
    let mut first = pool.submit(7, |_| vec![1, 2, 3]).unwrap();
    let mut second = pool.submit(7, |_| 12_u16).unwrap();
    let mut highest = pool.submit(i32::MAX, |_| "loaded").unwrap();
    assert_eq!(pool.pump(0), 0);
    assert_eq!(pool.pump(2), 2);
    assert_eq!(highest.try_take(), Some(Ok("loaded")));
    assert_eq!(first.try_take(), Some(Ok(vec![1, 2, 3])));
    assert!(first.try_take().is_none());
    assert!(second.try_take().is_none());
    assert!(lower.try_take().is_none());
    assert_eq!(pool.stats().queued, 2);
    assert_eq!(pool.pump(9), 2);
    assert_eq!(second.try_take(), Some(Ok(12)));
    assert_eq!(lower.try_take(), Some(Ok(false)));
    assert_eq!(pool.stats().reserved, 0);
    assert_eq!(pool.stats().completed, 4);
}

#[test]
fn results_hold_capacity_until_collected_or_dropped() {
    let pool = JobPool::with_budget(0, 2, 80).unwrap();
    let mut a = pool.submit_bytes(1, 64, |_| vec![1_u8; 64]).unwrap();
    assert!(matches!(
        pool.submit_bytes(2, usize::MAX, |_| ()),
        Err(JobError::ByteLimit)
    ));
    let b = pool.submit_bytes(1, 16, |_| [1_u8; 16]).unwrap();
    pool.pump(2);
    assert!(!b.cancel());
    assert_eq!(pool.stats().bytes, 80);
    assert_eq!(pool.stats().queued, 0);
    assert!(matches!(pool.submit(2, |_| ()), Err(JobError::Full)));
    assert_eq!(a.try_take().unwrap().unwrap().len(), 64);
    assert_eq!(pool.stats().bytes, 16);
    assert!(matches!(
        pool.submit_bytes(2, 65, |_| ()),
        Err(JobError::ByteLimit)
    ));
    drop(b);
    assert_eq!(pool.stats().bytes, 0);
    assert_eq!(pool.stats().reserved, 0);
    assert_eq!(pool.stats().rejected, 3);
}

#[test]
fn cancelling_releases_queued_captures_outside_the_lock() {
    let mut pool = JobPool::new(0, 3).unwrap();
    let child = pool.submit(10, |_| panic!("cancelled job ran")).unwrap();
    let mut parent = pool.submit(20, move |_| drop(child)).unwrap();
    assert!(parent.cancel());
    assert!(!parent.cancel());
    assert_eq!(parent.try_take(), Some(Err(JobError::Cancelled)));
    assert_eq!(pool.stats().cancelled, 2);
    assert_eq!(pool.stats().reserved, 0);
    let mut pending = pool.submit(0, |_| 3).unwrap();
    pool.shutdown();
    assert_eq!(pending.try_take(), Some(Err(JobError::Cancelled)));
    assert_eq!(pool.pump(3), 0);
}

#[cfg(panic = "unwind")]
#[test]
fn panic_returns_an_error_without_poisoning_future_work() {
    let pool = JobPool::new(0, 2).unwrap();
    let mut bad = pool
        .submit(2, |_| -> u32 { panic!("deliberate test") })
        .unwrap();
    let mut good = pool.submit(1, |_| 12).unwrap();
    assert_eq!(pool.pump(2), 2);
    assert_eq!(bad.try_take(), Some(Err(JobError::Panicked)));
    assert_eq!(good.try_take(), Some(Ok(12)));
    assert_eq!(pool.stats().panicked, 1);
    assert_eq!(pool.stats().reserved, 0);
}

#[cfg(not(target_arch = "wasm32"))]
mod threaded {
    use super::*;
    use std::{
        sync::mpsc::channel,
        time::{Duration, Instant},
    };
    const LIMIT: Duration = Duration::from_secs(5);

    #[test]
    fn native_workers_are_bounded_and_cancel_cooperatively() {
        let mut pool = JobPool::with_budget(2, 4, 120).unwrap();
        let (tx, rx) = channel();
        let mut jobs = Vec::new();
        for _ in 0..2 {
            let tx = tx.clone();
            let job = pool
                .submit_bytes(1, 50, move |stop| {
                    tx.send(thread::current().id()).unwrap();
                    let start = Instant::now();
                    while !stop.is_cancelled() && start.elapsed() < LIMIT {
                        thread::sleep(Duration::from_millis(1));
                    }
                    stop.is_cancelled()
                })
                .unwrap();
            jobs.push(job);
        }
        let a = rx.recv_timeout(LIMIT).unwrap();
        let b = rx.recv_timeout(LIMIT).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, thread::current().id());
        assert_ne!(b, thread::current().id());
        assert_eq!(pool.stats().running, 2);
        let pending = pool.submit_bytes(0, 20, |_| 8).unwrap();
        assert!(matches!(
            pool.submit_bytes(5, 1, |_| ()),
            Err(JobError::ByteLimit)
        ));
        assert_eq!(pool.pump(4), 0);
        assert!(jobs[0].try_take().is_none());
        assert!(pending.cancel());
        assert_eq!(pending.wait(), Err(JobError::Cancelled));
        assert!(jobs[0].cancel());
        assert!(!jobs[0].cancel());
        assert_eq!(jobs.remove(0).wait(), Err(JobError::Cancelled));
        assert_eq!(pool.submit(3, |_| 42).unwrap().wait(), Ok(42));
        pool.shutdown();
        assert_eq!(jobs.pop().unwrap().wait(), Err(JobError::Cancelled));
        let stats = pool.stats();
        assert_eq!(stats.cancelled, 3);
        assert_eq!(stats.completed, 1);
        assert_eq!(
            stats.bytes + stats.reserved + stats.running + stats.queued + stats.workers,
            0
        );
    }

    #[test]
    fn dropping_pool_joins_workers_and_keeps_already_ready_results() {
        let pool = JobPool::new(1, 2).unwrap();
        let ready = pool.submit(2, |_| 42).unwrap();
        let (tx, rx) = channel();
        let blocked = pool
            .submit(1, move |token| {
                tx.send(()).unwrap();
                let start = Instant::now();
                while !token.is_cancelled() && start.elapsed() < LIMIT {
                    thread::yield_now();
                }
            })
            .unwrap();
        rx.recv_timeout(LIMIT).unwrap();
        drop(pool);
        assert_eq!(blocked.wait(), Err(JobError::Cancelled));
        assert_eq!(ready.wait(), Ok(42));
    }

    #[test]
    fn racing_submissions_and_cancellations_never_exceed_capacity() {
        let pool = JobPool::with_budget(4, 32, 64).unwrap();
        thread::scope(|scope| {
            for producer in 0..8 {
                let pool = &pool;
                scope.spawn(move || {
                    for i in 0..200 {
                        let value = producer * 200 + i;
                        let job = pool.submit_bytes(i % 4, 2, move |_| value).unwrap();
                        let stats = pool.stats();
                        assert!(stats.running <= 4 && stats.reserved <= 32 && stats.bytes <= 64);
                        if i % 3 == 0 && job.cancel() {
                            assert_eq!(job.wait(), Err(JobError::Cancelled));
                        } else {
                            assert_eq!(job.wait(), Ok(value));
                        }
                    }
                });
            }
        });
        let stats = pool.stats();
        assert_eq!(stats.completed + stats.cancelled, 1600);
        assert_eq!(
            stats.bytes + stats.reserved + stats.running + stats.queued,
            0
        );
    }
}
