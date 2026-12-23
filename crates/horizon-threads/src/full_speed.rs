//! Keeps Windows from running this process in its power-saving execution mode (EcoQoS,
//! "efficiency mode") while long work that the player asked for is going on.

use std::sync::{Mutex, PoisonError};

static HOLDERS: Holders = Holders(Mutex::new(0));

/// While one of these lives, Windows does not slow this process down to save power, whatever
/// it makes of a process without a window in front. Elsewhere it does nothing.
#[derive(Debug)]
pub struct FullSpeed(());

impl FullSpeed {
    /// `None` in Battery Mode, where saving power is what the player asked for.
    pub fn hold() -> Option<Self> {
        if crate::sizing::battery() {
            return None;
        }
        HOLDERS.enter(|| set_full_speed(true));
        Some(Self(()))
    }
}

impl Drop for FullSpeed {
    fn drop(&mut self) {
        HOLDERS.leave(|| set_full_speed(false));
    }
}

/// How many hold it: the first turns it on and the last turns it off, both under the lock,
/// so that one level's end can't undo another's start.
struct Holders(Mutex<usize>);

impl Holders {
    fn enter(&self, turn_on: impl FnOnce()) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if *held == 0 {
            turn_on();
        }
        *held += 1;
    }
    fn leave(&self, turn_off: impl FnOnce()) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *held -= 1;
        if *held == 0 {
            turn_off();
        }
    }
}

/// Opts out of execution-speed throttling, or leaves the choice to Windows again. A version
/// that doesn't know the setting (before Windows 10 1709) refuses it, which costs nothing.
#[cfg(windows)]
fn set_full_speed(on: bool) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        ProcessPowerThrottling, SetProcessInformation,
    };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if on {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
        StateMask: 0,
    };
    // SAFETY: the pseudo handle needs no closing, and the pointer and size are those of the
    // structure this information class reads.
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            std::ptr::from_ref(&state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}
#[cfg(not(windows))]
fn set_full_speed(_on: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_holder_turns_it_on_and_the_last_one_off() {
        let holders = Holders(Mutex::new(0));
        let calls = std::cell::RefCell::new(Vec::new());
        let enter = || holders.enter(|| calls.borrow_mut().push("on"));
        let leave = || holders.leave(|| calls.borrow_mut().push("off"));
        enter();
        enter();
        leave();
        assert_eq!(*calls.borrow(), ["on"]);
        leave();
        assert_eq!(*calls.borrow(), ["on", "off"]);
        enter();
        assert_eq!(*calls.borrow(), ["on", "off", "on"]);
    }
}
