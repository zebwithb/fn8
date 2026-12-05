//! The recorder state for the top bar, read over the pipe. The only request sent is
//! `GetStatus`.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fn8_ipc::Client;
use fn8_types::events::RecorderState;
use fn8_types::ipc::{Event, Request, Status};

use crate::data::game_name;

/// What the top bar knows about the recorder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Recorder {
    /// No recorder answered on the pipe.
    #[default]
    NotRunning,
    /// The last status the recorder sent.
    Running(Status),
}

/// The symbol of the recorder state (design v2 section 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    /// Empty square frame: off, or no pipe.
    Frame,
    /// Square frame with a solid square: buffering.
    FrameDot,
    /// Solid square: saving.
    Solid,
    /// Solid triangle: error.
    Triangle,
}

impl Recorder {
    /// The symbol and the data text of the top bar.
    pub fn display(&self) -> (Symbol, String) {
        match self {
            Recorder::NotRunning => (Symbol::Frame, "Not running".to_owned()),
            Recorder::Running(s) => match s.state {
                RecorderState::Off => (Symbol::Frame, "Off".to_owned()),
                RecorderState::Buffering => {
                    let game = s.game.as_deref().map_or("Desktop", game_name);
                    let mb = s.limit_bytes / 1_000_000;
                    (
                        Symbol::FrameDot,
                        format!("{game} · {} s · {mb} MB", s.clip_seconds),
                    )
                }
                RecorderState::Saving => (Symbol::Solid, "Saving".to_owned()),
                RecorderState::Error => (
                    Symbol::Triangle,
                    s.error.clone().unwrap_or_else(|| "Error".to_owned()),
                ),
            },
        }
    }

    /// True when the buffer is on (the `On` cell of the `Buffer` switch).
    pub fn buffer_on(&self) -> bool {
        matches!(
            self,
            Recorder::Running(Status {
                state: RecorderState::Buffering | RecorderState::Saving,
                ..
            })
        )
    }
}

/// Asks the recorder once for its status and closes the pipe. Waits at most `timeout`.
pub fn fetch(timeout: Duration) -> Recorder {
    let Ok(client) = Client::connect(timeout) else {
        return Recorder::NotRunning;
    };
    let (mut sender, mut receiver) = client.split();
    if sender.send(&Request::GetStatus).is_err() {
        return Recorder::NotRunning;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(Some(event)) = receiver.recv() {
            if let Event::Status(status) = event {
                let _ = tx.send(status);
                return;
            }
        }
    });
    rx.recv_timeout(timeout)
        .map_or(Recorder::NotRunning, Recorder::Running)
}

/// Keeps `shared` current: one connection, one `GetStatus`, then the status events the
/// recorder pushes. Reconnects every 5 s while no recorder runs. `wake` runs on each change.
pub fn watch(shared: Arc<Mutex<Recorder>>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            if let Ok(client) = Client::connect(Duration::from_millis(500)) {
                let (mut sender, mut receiver) = client.split();
                if sender.send(&Request::GetStatus).is_ok() {
                    while let Ok(Some(event)) = receiver.recv() {
                        if let Event::Status(status) = event {
                            *shared.lock().unwrap_or_else(|p| p.into_inner()) =
                                Recorder::Running(status);
                            wake();
                        }
                    }
                }
                *shared.lock().unwrap_or_else(|p| p.into_inner()) = Recorder::NotRunning;
                wake();
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_bar_text_is_data_only() {
        let s = Status {
            state: RecorderState::Buffering,
            game: Some("Overwatch.exe".into()),
            clip_seconds: 30,
            limit_bytes: 20_000_000,
            encoder: String::new(),
            error: None,
        };
        let r = Recorder::Running(s);
        assert_eq!(
            r.display(),
            (Symbol::FrameDot, "Overwatch · 30 s · 20 MB".into())
        );
        assert!(r.buffer_on());
        assert_eq!(Recorder::NotRunning.display().1, "Not running");
        assert!(!Recorder::NotRunning.buffer_on());
    }
}
