//! Owner protection: the stop flag, owner input, Ctrl+C, the panic hook, the watchdog and
//! the execution state.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::TRUE;
use windows::Win32::System::Console::{
    CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT, SetConsoleCtrlHandler,
};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::core::BOOL;

use super::display;
use crate::EXIT_WATCHDOG;
use crate::report::InterruptReason;

/// The first stop reason, 0 while the run goes on.
static STOP: AtomicU8 = AtomicU8::new(0);
/// The `GetLastInputInfo` tick of the first owner input.
static INPUT_TICK: AtomicU32 = AtomicU32::new(0);
/// True after the run closed its window and restored the display.
static DONE: AtomicBool = AtomicBool::new(false);

/// How often the monitor thread reads the last input time.
const POLL: Duration = Duration::from_millis(20);

const REASONS: [InterruptReason; 5] = [
    InterruptReason::OwnerInput,
    InterruptReason::SessionLocked,
    InterruptReason::DisplayOff,
    InterruptReason::CtrlC,
    InterruptReason::WindowClosed,
];

/// Records `reason` unless another reason came first.
pub fn request_stop(reason: InterruptReason) {
    let code = REASONS.iter().position(|r| *r == reason).unwrap_or(0) as u8 + 1;
    let _ = STOP.compare_exchange(0, code, Ordering::SeqCst, Ordering::SeqCst);
}

/// The stop reason, or `None` while the run may go on.
pub fn stop_reason() -> Option<InterruptReason> {
    match STOP.load(Ordering::SeqCst) {
        0 => None,
        code => REASONS.get(usize::from(code - 1)).copied(),
    }
}

/// Tells the console handler that the window is closed and the display restored.
pub fn mark_done() {
    DONE.store(true, Ordering::SeqCst);
}

/// The tick count of the last keyboard or mouse input in this session.
pub fn last_input_tick() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid LASTINPUTINFO with cbSize set.
    let _ = unsafe { GetLastInputInfo(&mut info) };
    info.dwTime
}

/// Milliseconds from the first owner input to now, after an owner-input stop.
pub fn input_latency_ms() -> Option<u32> {
    (stop_reason() == Some(InterruptReason::OwnerInput)).then(|| {
        // SAFETY: GetTickCount has no preconditions.
        let now = unsafe { GetTickCount() };
        now.wrapping_sub(INPUT_TICK.load(Ordering::SeqCst))
    })
}

/// Starts the monitor thread. It requests a stop on owner input (when `watch_input`), and it
/// resets the display and ends the process with [`EXIT_WATCHDOG`] after `deadline`.
pub fn start_monitor(watch_input: bool, deadline: Duration) {
    let base = last_input_tick();
    let start = Instant::now();
    let spawned = std::thread::Builder::new()
        .name("fn8-bench-watch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(POLL);
                if watch_input && stop_reason().is_none() {
                    let tick = last_input_tick();
                    if tick != base {
                        INPUT_TICK.store(tick, Ordering::SeqCst);
                        request_stop(InterruptReason::OwnerInput);
                    }
                }
                if start.elapsed() > deadline {
                    eprintln!(
                        "fn8-bench: watchdog: the run took longer than {} s",
                        deadline.as_secs()
                    );
                    display::emergency_reset();
                    std::process::exit(i32::from(EXIT_WATCHDOG));
                }
            }
        });
    if let Err(e) = spawned {
        // Without the watchdog the run must not start.
        eprintln!("fn8-bench: cannot start the watchdog: {e}");
        std::process::exit(1);
    }
}

unsafe extern "system" fn console_handler(ctrl_type: u32) -> BOOL {
    request_stop(InterruptReason::CtrlC);
    if matches!(
        ctrl_type,
        CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT
    ) {
        // Windows ends the process when this handler returns. Give the render loop time to
        // restore the display itself, then reset it from here.
        let start = Instant::now();
        while !DONE.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(POLL);
        }
        display::emergency_reset();
    }
    TRUE
}

/// Installs the console handler (Ctrl+C, Ctrl+Break, close) and a panic hook that resets the
/// display before the default panic output.
pub fn install_handlers() {
    // SAFETY: `console_handler` is a valid handler for the whole process lifetime.
    if let Err(e) = unsafe { SetConsoleCtrlHandler(Some(console_handler), true) } {
        eprintln!("fn8-bench: no console handler: {e}");
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        display::emergency_reset();
        default_hook(info);
    }));
}

/// Keeps the display and the system on while it lives (`SetThreadExecutionState`).
pub struct ExecutionState;

impl ExecutionState {
    /// Sets `ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED` for this thread.
    pub fn hold() -> ExecutionState {
        // SAFETY: SetThreadExecutionState has no preconditions.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)
        };
        ExecutionState
    }
}

impl Drop for ExecutionState {
    fn drop(&mut self) {
        // SAFETY: SetThreadExecutionState has no preconditions. ES_CONTINUOUS alone clears it.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
