//! FFmpeg log messages go to `tracing`, not to stderr.

use std::ffi::{CStr, c_char, c_int, c_void};

use rsmpeg::ffi;

/// FFmpeg messages above this level (less important) are dropped.
const LEVEL: c_int = ffi::AV_LOG_WARNING as c_int;

/// Sets the FFmpeg log level to "warning" and sends each message to `tracing` (target
/// `ffmpeg`), so no raw FFmpeg line reaches the console. Call it once before FFmpeg runs.
pub fn route_to_tracing() {
    // SAFETY: both calls only store a value in FFmpeg globals; `forward` matches the callback
    // signature and stays valid for the life of the process.
    unsafe {
        ffi::av_log_set_level(LEVEL);
        ffi::av_log_set_callback(Some(forward));
    }
}

unsafe extern "C" fn forward(
    avcl: *mut c_void,
    level: c_int,
    fmt: *const c_char,
    vl: ffi::va_list,
) {
    if level > LEVEL || fmt.is_null() {
        return;
    }
    let mut line = [0 as c_char; 1024];
    let mut print_prefix: c_int = 1;
    // SAFETY: FFmpeg passes a valid format string and argument list for this call; `line` is a
    // writable buffer of the given size, and FFmpeg always ends it with a NUL.
    let text = unsafe {
        ffi::av_log_format_line2(
            avcl,
            level,
            fmt,
            vl,
            line.as_mut_ptr(),
            line.len() as c_int,
            &mut print_prefix,
        );
        CStr::from_ptr(line.as_ptr())
    };
    let text = text.to_string_lossy();
    let text = text.trim_end();
    if text.is_empty() {
        return;
    }
    if level <= ffi::AV_LOG_ERROR as c_int {
        tracing::error!(target: "ffmpeg", "{text}");
    } else {
        tracing::warn!(target: "ffmpeg", "{text}");
    }
}
