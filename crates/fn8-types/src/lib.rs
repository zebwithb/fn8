//! Shared contracts for fn8.
//!
//! Owner: the integrator (main thread). Work packages read this crate but do not
//! edit it. To change it, put a "Contract change request" in your final report.
//!
//! Time: every timestamp that crosses a crate boundary is [`Ticks`], the QPC
//! clock in 100 ns units. Windows.Graphics.Capture `SystemRelativeTime` and the
//! WASAPI `u64QPCPosition` already use this unit and base.

pub mod budget;
pub mod clip;
pub mod config;
pub mod edit;
pub mod events;
pub mod highlight;
pub mod ipc;
pub mod logs;
pub mod media;
pub mod time;
pub mod tracks;

pub use time::Ticks;
