//! Push-to-talk of the microphone (WP-MD5, `docs/workplan/WP-MD5.md`).
//!
//! [`TalkSwitch`] holds the state of the push-to-talk key, shared between the thread that
//! gets the key events and the audio thread: off (no push-to-talk, the microphone records all
//! the time), up, or down. [`MicGate`] runs on each packet of the microphone stream, after the
//! noise filter and before the mixer, so the clip mix and the `Mic` track both get the gated
//! sound. While the key is up the samples become zero. Each edge fades linearly over
//! [`TALK_FADE_FRAMES`] (20 ms), so no click goes into the clip, and the close starts
//! [`TALK_TAIL_FRAMES`] (150 ms) after the key-up, so the end of a word stays.
//!
//! The gate reads the switch once for each packet (10 ms of sound). A packet that the audio
//! thread reads after an edge holds sound from up to about 20 ms before the edge: the gate
//! then opens that much early and closes that much late. The key event itself can be late:
//! while the listener batches mouse records (a mouse side button is a key of fn8), it reaches
//! the switch 8 to 16 ms after the press. Then at most the first 20 ms of the voice, which
//! the fade-in dims anyway, stay out of the clip.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::capture::SAMPLE_RATE;

/// The fade of the gate at each edge: 20 ms at 48 kHz.
pub const TALK_FADE_FRAMES: u32 = SAMPLE_RATE / 50;

/// The release tail: the gate stays open this long after the key-up (150 ms at 48 kHz), then
/// fades out.
pub const TALK_TAIL_FRAMES: u32 = SAMPLE_RATE * 3 / 20;

/// The state of the push-to-talk key, as [`TalkSwitch::state`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalkState {
    /// Push-to-talk is off (`audio.push_to_talk_vk` is 0): the microphone records all the
    /// time.
    Off,
    /// Push-to-talk is on and its key is up: the microphone is silent.
    Up,
    /// Push-to-talk is on and its key is held: the microphone records.
    Down,
}

const OFF: u8 = 0;
const UP: u8 = 1;
const DOWN: u8 = 2;

/// The shared state of the push-to-talk key. The owner of the key events sets it; the
/// [`MicGate`] of each microphone stream reads it. Equal only to itself, so an
/// [`crate::AudioPlan`] with a switch compares by identity.
#[derive(Debug, Default)]
pub struct TalkSwitch {
    state: AtomicU8,
}

impl TalkSwitch {
    /// A switch in the state [`TalkState::Off`].
    pub const fn new() -> TalkSwitch {
        TalkSwitch {
            state: AtomicU8::new(OFF),
        }
    }

    /// Sets push-to-talk on with its key up ([`TalkState::Up`]) or off ([`TalkState::Off`]),
    /// in one store. For the start and for each change of the push-to-talk key: a new key
    /// starts up.
    pub fn reset(&self, on: bool) {
        self.state
            .store(if on { UP } else { OFF }, Ordering::Release);
    }

    /// The key went down (`held`) or up. No effect while push-to-talk is off.
    pub fn set_held(&self, held: bool) {
        let next = if held { DOWN } else { UP };
        let _ = self
            .state
            .try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now != OFF).then_some(next)
            });
    }

    /// The state now.
    pub fn state(&self) -> TalkState {
        match self.state.load(Ordering::Acquire) {
            OFF => TalkState::Off,
            UP => TalkState::Up,
            _ => TalkState::Down,
        }
    }

    /// True while the microphone of a clip is silent: push-to-talk is on and its key is up.
    pub fn mic_held(&self) -> bool {
        self.state() == TalkState::Up
    }
}

impl PartialEq for TalkSwitch {
    fn eq(&self, other: &TalkSwitch) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for TalkSwitch {}

/// The gate of one microphone stream. A new stream gets a new gate, which starts in the state
/// of the switch without a fade.
pub(crate) struct MicGate {
    switch: std::sync::Arc<TalkSwitch>,
    /// The gain in steps of `1 / TALK_FADE_FRAMES`: 0 is closed, [`TALK_FADE_FRAMES`] is open.
    level: u32,
    /// The switch said open at the last packet.
    open: bool,
    /// The frames of the release tail still to come.
    tail: u32,
}

impl MicGate {
    /// The gate of `switch`, settled in its state now.
    pub(crate) fn new(switch: std::sync::Arc<TalkSwitch>) -> MicGate {
        let open = switch.state() != TalkState::Up;
        MicGate {
            switch,
            level: if open { TALK_FADE_FRAMES } else { 0 },
            open,
            tail: 0,
        }
    }

    /// Reads the switch for the next packet. True when the gate passes the packet unchanged:
    /// open, with no fade running. Calling it again before the packet changes nothing.
    pub(crate) fn passes(&mut self) -> bool {
        let open = self.switch.state() != TalkState::Up;
        if open {
            self.tail = 0;
        } else if self.open {
            // The key-up: the tail starts.
            self.tail = TALK_TAIL_FRAMES;
        }
        self.open = open;
        open && self.level == TALK_FADE_FRAMES
    }

    /// Gates `samples` (interleaved, `channels` per frame) in place: unchanged while open,
    /// zeros while closed, a linear fade of [`TALK_FADE_FRAMES`] at each edge, and
    /// [`TALK_TAIL_FRAMES`] open after a key-up.
    pub(crate) fn process(&mut self, samples: &mut [f32], channels: u16) {
        if self.passes() {
            return;
        }
        if !self.open && self.tail == 0 && self.level == 0 {
            samples.fill(0.0);
            return;
        }
        let channels = usize::from(channels.max(1));
        let step = 1.0 / TALK_FADE_FRAMES as f32;
        for frame in samples.chunks_exact_mut(channels) {
            if self.open || self.tail > 0 {
                self.tail = self.tail.saturating_sub(u32::from(!self.open));
                self.level = (self.level + 1).min(TALK_FADE_FRAMES);
            } else {
                self.level = self.level.saturating_sub(1);
            }
            let gain = self.level as f32 * step;
            for sample in frame {
                *sample *= gain;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;

    /// 10 ms packets of 48 kHz, as WASAPI gives them.
    const PACKET: usize = 480;

    /// Runs `frames` frames of `value` on all `channels` through `gate` in packets, with
    /// `edge(frame)` called before each packet. Returns channel 0 of the output.
    fn run(
        gate: &mut MicGate,
        frames: usize,
        channels: u16,
        value: f32,
        mut edge: impl FnMut(usize),
    ) -> Vec<f32> {
        let mut out = Vec::with_capacity(frames);
        let mut start = 0;
        while start < frames {
            edge(start);
            let n = PACKET.min(frames - start);
            let mut packet = vec![value; n * usize::from(channels)];
            gate.process(&mut packet, channels);
            out.extend(packet.chunks_exact(usize::from(channels)).map(|f| {
                assert!(f.iter().all(|&s| s == f[0]), "the channels differ");
                f[0]
            }));
            start += n;
        }
        out
    }

    fn switch(state: TalkState) -> Arc<TalkSwitch> {
        let switch = Arc::new(TalkSwitch::new());
        if state != TalkState::Off {
            switch.reset(true);
            switch.set_held(state == TalkState::Down);
        }
        switch
    }

    #[test]
    fn the_switch_follows_the_setting_and_the_key() {
        let s = TalkSwitch::new();
        assert_eq!(s.state(), TalkState::Off);
        s.set_held(true);
        assert_eq!(s.state(), TalkState::Off, "no key state while off");
        s.reset(true);
        assert!(s.mic_held());
        s.set_held(true);
        assert_eq!(s.state(), TalkState::Down);
        // A new key starts up: a stale key-down does not stay.
        s.reset(true);
        assert_eq!(s.state(), TalkState::Up, "a reset starts up");
        s.set_held(true);
        s.set_held(false);
        assert_eq!(s.state(), TalkState::Up);
        s.reset(false);
        assert_eq!(s.state(), TalkState::Off);
        assert!(!s.mic_held());
        assert_ne!(&TalkSwitch::new(), &TalkSwitch::new());
    }

    /// Off and held pass each sample unchanged; up gives zeros.
    #[test]
    fn open_passes_and_closed_gives_zeros() {
        for (state, want) in [
            (TalkState::Off, 0.25),
            (TalkState::Down, 0.25),
            (TalkState::Up, 0.0),
        ] {
            let mut gate = MicGate::new(switch(state));
            let mut samples: Vec<f32> = (0..2 * PACKET).map(|i| i as f32 / 4096.0).collect();
            let input = samples.clone();
            gate.process(&mut samples, 2);
            if want == 0.0 {
                assert!(samples.iter().all(|&s| s == 0.0), "{state:?}");
            } else {
                assert_eq!(samples, input, "{state:?}");
            }
            let out = run(&mut gate, 3 * PACKET, 1, 0.25, |_| {});
            assert!(out.iter().all(|&s| s == want), "{state:?}");
        }
    }

    /// The open fades in over exactly 20 ms; the key-up keeps it open for exactly 150 ms,
    /// then it fades out over exactly 20 ms.
    #[test]
    fn the_fade_and_the_release_tail_have_their_lengths() {
        let fade = TALK_FADE_FRAMES as usize;
        let tail = TALK_TAIL_FRAMES as usize;
        assert_eq!((fade, tail), (960, 7_200));
        let s = switch(TalkState::Up);
        let mut gate = MicGate::new(Arc::clone(&s));
        let press = 4 * PACKET;
        let release = press + 30 * PACKET;
        let out = run(&mut gate, release + 20 * PACKET, 1, 1.0, |frame| {
            if frame == press {
                s.set_held(true);
            } else if frame == release {
                s.set_held(false);
            }
        });
        assert!(out[..press].iter().all(|&g| g == 0.0));
        // Fade in: the gain rises in equal steps and reaches 1 at the last frame of 20 ms.
        assert_eq!(out[press + fade - 1], 1.0);
        assert!(out[press + fade - 2] < 1.0);
        assert!((out[press] - 1.0 / 960.0).abs() < 1e-6);
        assert!(out[press + fade..release].iter().all(|&g| g == 1.0));
        // The tail: full gain for 150 ms after the key-up.
        assert!(out[release..release + tail].iter().all(|&g| g == 1.0));
        // Fade out: 20 ms to 0, then zeros.
        let closed = release + tail;
        assert!(out[closed] < 1.0 && out[closed] > 0.99);
        assert!(out[closed + fade - 2] > 0.0);
        assert_eq!(out[closed + fade - 1], 0.0);
        assert!(out[closed + fade..].iter().all(|&g| g == 0.0));
    }

    /// A press again within the tail keeps the voice: no dip at all.
    #[test]
    fn a_press_within_the_tail_keeps_the_gate_open() {
        let s = switch(TalkState::Down);
        let mut gate = MicGate::new(Arc::clone(&s));
        let out = run(&mut gate, 40 * PACKET, 1, 1.0, |frame| {
            if frame == 10 * PACKET {
                s.set_held(false);
            } else if frame == 20 * PACKET {
                s.set_held(true);
            }
        });
        assert!(out.iter().all(|&g| g == 1.0));
    }

    /// No click: with a full-scale constant input (the worst case for a gain step), each
    /// sample step at an edge stays within the step of a 20 ms linear fade, also when the key
    /// flips in the middle of a fade, for mono and stereo packets.
    #[test]
    fn no_edge_steps_more_than_a_20_ms_fade() {
        let limit = 1.0 / TALK_FADE_FRAMES as f32 + 1e-6;
        for channels in [1, 2] {
            let s = switch(TalkState::Up);
            let mut gate = MicGate::new(Arc::clone(&s));
            // Edges every 1 to 47 packets, also within fades and tails.
            let flips = [3usize, 4, 5, 22, 23, 40, 41, 42, 70, 71, 118];
            let out = run(&mut gate, 130 * PACKET, channels, 1.0, |frame| {
                if let Some(i) = flips.iter().position(|&p| p * PACKET == frame) {
                    s.set_held(i % 2 == 0);
                }
            });
            let steps = out.windows(2).map(|w| (w[1] - w[0]).abs());
            let worst = steps.fold(0.0f32, f32::max);
            assert!(
                worst <= limit,
                "{channels} channels: a step of {worst}, limit {limit}"
            );
            assert!(out.contains(&1.0) && out.contains(&0.0));
        }
    }

    /// A gate that starts while push-to-talk is off passes; push-to-talk on (key up) closes
    /// it with a tail and a fade, off again opens it with a fade.
    #[test]
    fn the_setting_changes_a_running_gate() {
        let s = switch(TalkState::Off);
        let mut gate = MicGate::new(Arc::clone(&s));
        let on = 2 * PACKET;
        let off = 40 * PACKET;
        let out = run(&mut gate, 50 * PACKET, 1, 1.0, |frame| {
            if frame == on {
                s.reset(true);
            } else if frame == off {
                s.reset(false);
            }
        });
        let fade = TALK_FADE_FRAMES as usize;
        let closed = on + TALK_TAIL_FRAMES as usize + fade;
        assert!(
            out[..on + TALK_TAIL_FRAMES as usize]
                .iter()
                .all(|&g| g == 1.0)
        );
        assert!(out[closed..off].iter().all(|&g| g == 0.0));
        assert_eq!(out[off + fade - 1], 1.0);
        assert!(out[off..off + fade - 1].iter().all(|&g| g < 1.0));
    }

    /// The gate works before the mixer: with the key up the microphone adds nothing to the
    /// mix (and so to its track, a group of the same mixer), also after the noise filter;
    /// with the key held the voice reaches it.
    #[test]
    fn the_mix_gets_no_mic_while_the_key_is_up() {
        use fn8_types::Ticks;

        use crate::denoise::test_signal::voice;
        use crate::denoise::{MicDenoiser, MicSteps, push_packet};
        use crate::mixer::MultiStreamMixer;

        let start = Ticks::from_secs(10);
        // 500 ms of a stereo voice in 10 ms packets.
        let input: Vec<f32> = (0..50 * PACKET)
            .flat_map(|i| [voice(i), voice(i)])
            .collect();
        for filter in [false, true] {
            for held in [false, true] {
                let s = switch(if held { TalkState::Down } else { TalkState::Up });
                let mut gate = MicGate::new(s);
                let mut mixer = MultiStreamMixer::new(SAMPLE_RATE, 1, start);
                let id = mixer.add_stream();
                let mut denoise = filter.then(MicDenoiser::new);
                let mut cleaned = Vec::new();
                for (n, packet) in input.chunks(2 * PACKET).enumerate() {
                    push_packet(
                        &mut mixer,
                        id,
                        Some(start + Ticks::from_millis(10 * n as i64)),
                        packet,
                        2,
                        MicSteps {
                            denoise: denoise.as_mut(),
                            gate: Some(&mut gate),
                        },
                        &mut cleaned,
                    );
                }
                let mut chunks = Vec::new();
                mixer.emit_until(start + Ticks::from_millis(400), &mut chunks);
                let peak = chunks
                    .iter()
                    .flat_map(|c| c.samples.iter())
                    .fold(0.0f32, |m, &s| m.max(s.abs()));
                if held {
                    assert!(
                        peak > 0.05,
                        "filter {filter}: the held voice peaks at {peak}"
                    );
                } else {
                    assert_eq!(peak, 0.0, "filter {filter}");
                }
            }
        }
    }

    /// The CPU limit of the gate (release build): 60 s of a stereo microphone in 10 ms
    /// packets, with the key pressed for 1 s every 2 s (so fades, tails and both steady
    /// states all run), cost under 0.05% of one core: under 30 ms. Run it with
    /// `cargo test --release -p fn8-audio measure_talk_gate -- --ignored --nocapture`.
    #[test]
    #[ignore = "measure: a release build gives the true number"]
    fn measure_talk_gate_cpu() {
        const SECONDS: usize = 60;
        const LIMIT: Duration = Duration::from_millis(30);
        let packets = SECONDS * 100;
        let s = switch(TalkState::Up);
        let mut gate = MicGate::new(Arc::clone(&s));
        let mut packet = vec![0.0f32; PACKET * 2];
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let mut busy = Duration::ZERO;
            for n in 0..packets {
                s.set_held(n % 200 < 100);
                packet.fill(0.5);
                let start = Instant::now();
                gate.process(std::hint::black_box(&mut packet), 2);
                busy += start.elapsed();
            }
            std::hint::black_box(&packet);
            best = best.min(busy);
        }
        let share = best.as_secs_f64() / SECONDS as f64 * 100.0;
        println!(
            "{SECONDS} s of a stereo mic through the gate: {best:?} ({share:.4}% of one core)"
        );
        assert!(
            best < LIMIT,
            "the gate took {best:?} for {SECONDS} s, limit {LIMIT:?}"
        );
    }
}
