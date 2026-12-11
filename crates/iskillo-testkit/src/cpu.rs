//! How long the calling thread has run on a CPU, for tests that time work
//! (#76).
//!
//! A test that compares how long work takes at two sizes, timed by the
//! clock on the wall, measures the machine as much as the code: on a busy
//! machine (CI's shared runners, or several builds on one computer) the
//! thread waits for a CPU for longer on the long run than on the short one,
//! and the ratio says nothing about the code. The time the thread spends
//! running doesn't count waiting, for a CPU or for the disk, so the ratio
//! is the code's again. The work timed must run on the calling thread. On
//! a virtual machine (CI's runners) it can still include time the
//! hypervisor gave the CPU to another machine, if the guest isn't told of
//! it, so a test still keeps the quickest of several tries.
//!
//! - Linux and macOS: `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`, user and
//!   system time, in nanoseconds (POSIX; macOS has it since 10.12).
//! - Windows: `QueryThreadCycleTime`, the CPU cycles charged to the thread,
//!   converted to time at a rate measured once per process. `GetThreadTimes`
//!   would give time directly but only moves at each clock tick (about
//!   15.6 ms), coarser than much of the work timed. Microsoft's
//!   documentation of `QueryThreadCycleTime` warns not to convert its cycles
//!   to elapsed time: the rate is an estimate. A ratio of two readings
//!   doesn't depend on it; only fixed amounts of time do (the proportion
//!   tests' 15 ms slack, and this module's own test, which doesn't bound it
//!   on Windows).

use std::time::Duration;

/// The CPU time the calling thread has used so far. Only differences
/// between two readings on the same thread mean anything.
pub fn thread_cpu_time() -> Duration {
    imp::now()
}

/// Runs `work` and returns what it gave and the CPU time it took on this
/// thread.
pub fn cpu_timed<R>(work: impl FnOnce() -> R) -> (R, Duration) {
    let start = thread_cpu_time();
    let made = work();
    (made, thread_cpu_time().saturating_sub(start))
}

#[cfg(unix)]
mod imp {
    use std::time::Duration;

    pub fn now() -> Duration {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `now` is a valid, writable timespec for the call.
        let failed = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
        assert_eq!(failed, 0, "this thread's CPU time can be read");
        Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
    }

    fn cycles() -> u64 {
        let mut cycles = 0u64;
        // SAFETY: GetCurrentThread's pseudo handle needs no closing, and
        // `cycles` is a valid, writable u64 for the call.
        let ok = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        assert_ne!(ok, 0, "this thread's CPU cycles can be read");
        cycles
    }

    /// Cycles per nanosecond: the most measured over a few short spins, as
    /// a spin the thread was taken off the CPU during counts fewer cycles
    /// for its time on the wall, never more.
    fn rate() -> f64 {
        static RATE: OnceLock<f64> = OnceLock::new();
        *RATE.get_or_init(|| {
            (0..8)
                .map(|_| {
                    let (from, start) = (cycles(), Instant::now());
                    while start.elapsed() < Duration::from_millis(2) {}
                    let spun = start.elapsed();
                    (cycles() - from) as f64 / spun.as_nanos() as f64
                })
                .fold(f64::MIN_POSITIVE, f64::max)
        })
    }

    pub fn now() -> Duration {
        Duration::from_nanos((cycles() as f64 / rate()) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn spinning_takes_cpu_time_and_sleeping_does_not() {
        let (_, spun) = cpu_timed(|| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(50) {}
        });
        let (_, slept) = cpu_timed(|| std::thread::sleep(Duration::from_millis(200)));

        // Spinning for 50 ms on the wall runs at most that long; on a busy
        // machine less. Sleeping runs hardly at all. On Windows the time is
        // cycles at an estimated rate, which a busy machine can make too
        // low and the time too long, so there spinning is only compared
        // with sleeping.
        if !cfg!(windows) {
            assert!(spun <= Duration::from_millis(60), "{spun:?}");
            assert!(slept < Duration::from_millis(20), "{slept:?}");
        }
        assert!(spun > slept * 4, "spun {spun:?}, slept {slept:?}");
    }
}
