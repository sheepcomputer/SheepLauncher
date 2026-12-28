use crate::{Engine, runtime::setting};
use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Debug)]
pub(crate) enum Failure {
    Retry(String),
    Terminal(String),
}

pub(crate) fn download<T: Send>(
    engine: &Engine,
    jobs: Vec<T>,
    serial: bool,
    cancel: &dyn Fn() -> bool,
    attempt: impl Fn(&mut T, &dyn Fn() -> bool) -> Result<(), Failure> + Sync,
) -> Result<(), String> {
    let global = engine.effective_global()?;
    let concurrent = if serial {
        1
    } else {
        setting(&global, "NumberOfConcurrentDownloads")
            .parse::<usize>()
            .unwrap_or(6)
            .clamp(1, 99)
    };
    let retries = setting(&global, "NetworkRetryLimit")
        .parse::<usize>()
        .unwrap_or(2)
        .min(99);
    let mut pending = jobs;
    let mut error = None;
    for round in 0..=retries {
        if cancel() || engine.stopping() {
            return Err("Aborted".into());
        }
        if pending.is_empty() {
            break;
        }
        let count = concurrent.min(pending.len());
        let queue = Mutex::new(VecDeque::from(std::mem::take(&mut pending)));
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let (tx, rx) = mpsc::channel();
            for _ in 0..count {
                let tx = tx.clone();
                let queue = &queue;
                let stop = &stop;
                let stopped = move || stop.load(Ordering::Acquire);
                let attempt = &attempt;
                scope.spawn(move || {
                    while !stopped() {
                        let Some(mut job) = queue.lock().unwrap().pop_front() else {
                            break;
                        };
                        if let Err(failure) = attempt(&mut job, &stopped)
                            && tx.send((job, failure)).is_err()
                        {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            loop {
                if cancel() || engine.stopping() {
                    stop.store(true, Ordering::Release);
                    return Err("Aborted".to_owned());
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok((job, Failure::Retry(_))) if round < retries => pending.push(job),
                    Ok((_, Failure::Retry(message) | Failure::Terminal(message))) => {
                        error.get_or_insert(message);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
        })?;
    }
    error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::atomic::AtomicUsize, time::Instant};

    fn engine(concurrent: usize, retries: usize) -> (tempfile::TempDir, Engine) {
        let root = tempfile::tempdir().unwrap();
        let (engine, _) = Engine::open(root.path().join("data"), root.path().to_owned()).unwrap();
        engine
            .settings_update(crate::Config::from([
                ("NetworkRetryLimit".into(), retries.to_string()),
                ("NumberOfConcurrentDownloads".into(), concurrent.to_string()),
            ]))
            .unwrap();
        (root, engine)
    }

    #[test]
    fn failed_jobs_retry_in_rounds_and_terminal_jobs_never_repeat() {
        let (_root, engine) = engine(3, 2);
        let visits = Mutex::new(Vec::new());
        let result = download(
            &engine,
            vec![(1, 0), (2, 0), (3, 0)],
            true,
            &|| false,
            |(id, attempt), _| {
                visits.lock().unwrap().push(*id);
                *attempt += 1;
                match *id {
                    1 if *attempt < 3 => Err(Failure::Retry("transient".into())),
                    2 => Err(Failure::Terminal("missing".into())),
                    _ => Ok(()),
                }
            },
        );
        assert_eq!(result.unwrap_err(), "missing");
        assert_eq!(*visits.lock().unwrap(), [1, 2, 3, 1, 1]);
    }

    #[test]
    fn no_retries_when_disabled_and_attempts_are_bounded() {
        for retries in [0, 2] {
            let (_root, engine) = engine(4, retries);
            let visits = AtomicUsize::new(0);
            let result = download(&engine, vec![()], false, &|| false, |_, _| {
                visits.fetch_add(1, Ordering::Relaxed);
                Err(Failure::Retry("transient".into()))
            });
            assert_eq!(result.unwrap_err(), "transient");
            assert_eq!(visits.load(Ordering::Relaxed), retries + 1);
        }
    }

    #[test]
    fn respects_concurrency_and_cancels_in_flight_and_queued_jobs() {
        let (_root, engine) = engine(2, 3);
        let visits = AtomicUsize::new(0);
        let deadline = Instant::now() + Duration::from_secs(2);
        let result = download(
            &engine,
            vec![(); 5],
            false,
            &|| visits.load(Ordering::Acquire) >= 2 || Instant::now() >= deadline,
            |_, stop| {
                visits.fetch_add(1, Ordering::AcqRel);
                while !stop() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(Failure::Retry("interrupted".into()))
            },
        );
        assert_eq!(result.unwrap_err(), "Aborted");
        assert_eq!(visits.load(Ordering::Acquire), 2);
        assert!(Instant::now() < deadline);
    }
}
