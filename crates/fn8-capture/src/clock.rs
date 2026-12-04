use std::sync::LazyLock;

use fn8_types::Ticks;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

static FREQUENCY: LazyLock<i64> = LazyLock::new(|| {
    let mut f = 0i64;
    // SAFETY: `f` is a valid out pointer. The call cannot fail on Windows XP and later.
    unsafe { QueryPerformanceFrequency(&mut f) }.expect("QueryPerformanceFrequency");
    f
});

/// The current QueryPerformanceCounter time in 100 ns units.
///
/// This is the clock and the unit of `Direct3D11CaptureFrame::SystemRelativeTime` and of the
/// WASAPI `u64QPCPosition`.
pub fn qpc_now() -> Ticks {
    let mut count = 0i64;
    // SAFETY: `count` is a valid out pointer. The call cannot fail on Windows XP and later.
    unsafe { QueryPerformanceCounter(&mut count) }.expect("QueryPerformanceCounter");
    Ticks((i128::from(count) * i128::from(Ticks::PER_SECOND) / i128::from(*FREQUENCY)) as i64)
}
