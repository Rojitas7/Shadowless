//! Graceful exit on SIGTERM and SIGINT (session logout, systemd, test tooling).
//!
//! The handler only sets a flag, which is async-signal-safe. A Slint timer on the UI thread sees the flag and takes
//! the same path as a normal quit: drop the tray, then leave the event loop. `run` then drops the worker, player and
//! window in that order, so the window is unmapped and its Wayland objects are released before the process ends,
//! instead of the connection simply vanishing. A watchdog bounds the teardown: if it hangs, the process exits anyway.
//! Repeated signals change nothing (idempotent).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static REQUESTED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// Upper bound for the graceful teardown after the signal is seen.
pub(crate) const TEARDOWN_LIMIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
/// Conventional exit status for "terminated by SIGTERM" when the watchdog has to end a stuck teardown.
const WATCHDOG_STATUS: i32 = 128 + SIGTERM;

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
    fn _exit(status: i32) -> !;
}

extern "C" fn on_signal(_: i32) {
    REQUESTED.store(true, Ordering::SeqCst);
}

/// Installs the handlers and returns the timer that drives the teardown; keep it alive for the event loop's lifetime.
pub(crate) fn install(quit: impl Fn() + 'static) -> slint::Timer {
    for signum in [SIGTERM, SIGINT] {
        // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
        unsafe { signal(signum, on_signal as extern "C" fn(i32) as usize) };
    }
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, POLL, move || {
        if begin() {
            arm_watchdog();
            quit();
        }
    });
    timer
}

/// True exactly once, after a signal arrived: the caller then arms the watchdog and quits.
fn begin() -> bool {
    if !REQUESTED.load(Ordering::SeqCst) || STARTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    true
}

fn arm_watchdog() {
    eprintln!("Shadowless: termination requested; closing the window");
    let _ = std::thread::Builder::new().name("termination-watchdog".into()).spawn(|| {
        std::thread::sleep(TEARDOWN_LIMIT);
        eprintln!("Shadowless: shutdown did not finish within {TEARDOWN_LIMIT:?}; exiting");
        // SAFETY: _exit ends the process without running destructors that may be the ones stuck.
        unsafe { _exit(WATCHDOG_STATUS) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_starts_one_teardown_however_often_it_arrives() {
        assert!(!begin(), "nothing happens before a signal");
        on_signal(SIGTERM);
        on_signal(SIGINT);
        assert!(begin());
        on_signal(SIGTERM);
        assert!(!begin() && !begin(), "repeated signals do not restart the teardown");
    }
}
