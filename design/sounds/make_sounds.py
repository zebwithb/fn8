"""Makes the three fn8 confirmation sounds and checks them.

Output (owner choice, 2026-12-04: "soft retro is the best one"):
    assets/sounds/saved.wav   soft retro: a filtered triangle wave, two low "bloop" notes that go up (G4, C5)
    assets/sounds/error.wav   the same style, lower and going down (A3, E3), so it is clearly different
    assets/sounds/mark.wav    the save sound 1.5 times higher (D5, G5), same timing (owner choice, 2026-12-19:
                              the mark key plays it at half the save volume, so a mark sounds different from a save)

Format: 48 kHz, 16-bit, mono. Limits (the script fails if one is exceeded):
    length  200 ms or shorter
    peak    -3 dBFS or lower

The script never plays a sound. The output is the same on each run.

Usage:
    python design/sounds/make_sounds.py           write the files, then check them
    python design/sounds/make_sounds.py --check   check the files on disk only
Only the Python standard library is necessary.
"""

from __future__ import annotations

import math
import struct
import sys
import wave
from pathlib import Path

RATE = 48_000
MAX_SECONDS = 0.200
MAX_PEAK_DBFS = -3.0
TARGET_PEAK_DBFS = -6.0
FULL_SCALE = 32_767
# The largest permitted sample value: full scale lowered by 3 dB.
MAX_PEAK_SAMPLE = int(FULL_SCALE * 10 ** (MAX_PEAK_DBFS / 20))
# The first and the last sample must be near zero, or the sound starts or ends with a click.
MAX_EDGE_SAMPLE = 64
# The save sound must have at least this many times the zero crossings of the error sound.
MIN_PITCH_RATIO = 2.0
# The pitch of the mark sound against the save sound (the owner heard ffmpeg `asetrate=48000*1.5`).
MARK_PITCH = 1.5
# The mark sound must have at least this many times the zero crossings of the save sound.
MIN_MARK_RATIO = 1.3

OUT_DIR = Path(__file__).resolve().parents[2] / "assets" / "sounds"


def raised_cosine(position: float) -> float:
    """Smooth step from 0 to 1 for a position from 0 to 1."""
    return 0.5 - 0.5 * math.cos(math.pi * min(max(position, 0.0), 1.0))


def triangle_note(seconds: float, frequency: float, attack: float, decay_tau: float) -> list[float]:
    """One triangle-wave note (the retro-console voice) with a raised-cosine attack and an exponential decay."""
    samples = []
    phase = 0.0
    for index in range(round(seconds * RATE)):
        phase = (phase + frequency / RATE) % 1.0
        time = index / RATE
        envelope = raised_cosine(time / attack) * math.exp(-max(0.0, time - attack) / decay_tau)
        samples.append((4 * abs(phase - 0.5) - 1) * envelope)
    return samples


def lowpass(samples: list[float], cutoff: float, q: float = 0.707) -> list[float]:
    """RBJ biquad low-pass. It rounds off the triangle's sharp corners: the 'soft' in soft retro."""
    w = 2 * math.pi * cutoff / RATE
    alpha = math.sin(w) / (2 * q)
    b0 = b2 = (1 - math.cos(w)) / 2
    b1 = 1 - math.cos(w)
    a0, a1, a2 = 1 + alpha, -2 * math.cos(w), 1 - alpha
    out, x1, x2, y1, y2 = [], 0.0, 0.0, 0.0, 0.0
    for value in samples:
        y = (b0 * value + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2) / a0
        x2, x1, y2, y1 = x1, value, y1, y
        out.append(y)
    return out


def fade_out(samples: list[float], seconds: float = 0.012) -> list[float]:
    """Raised-cosine fade over the last samples, so the sound ends without a click."""
    count = min(len(samples), round(seconds * RATE))
    for index in range(count):
        samples[-1 - index] *= raised_cosine(index / count)
    return samples


def mix(parts: list[tuple[float, list[float]]], seconds: float) -> list[float]:
    """Adds notes into one buffer. Each part is (start time in seconds, samples); samples past the end are cut."""
    buffer = [0.0] * round(seconds * RATE)
    for start, samples in parts:
        offset = round(start * RATE)
        for index, value in enumerate(samples[: len(buffer) - offset]):
            buffer[offset + index] += value
    return buffer


def to_pcm(samples: list[float], peak_dbfs: float = TARGET_PEAK_DBFS) -> list[int]:
    """Scales the buffer so that its peak is at `peak_dbfs`, as 16-bit integers."""
    peak = max(abs(value) for value in samples)
    scale = FULL_SCALE * 10 ** (peak_dbfs / 20) / peak
    return [round(value * scale) for value in samples]


def saved_sound(pitch: float = 1.0) -> list[int]:
    """Soft retro: G4 then C5 (a rising fourth), triangle waves through a 2.2 kHz low-pass.

    The peak level is the one the owner heard in the preview (-7.6 dBFS). `pitch` multiplies the notes
    and the low-pass (the mark sound: `MARK_PITCH`); the timing stays.
    """
    first = triangle_note(0.090, 392.00 * pitch, attack=0.004, decay_tau=0.035)
    second = triangle_note(0.110, 523.25 * pitch, attack=0.004, decay_tau=0.035)
    return to_pcm(fade_out(lowpass(mix([(0.000, first), (0.060, second)], seconds=0.170), 2200 * pitch)), peak_dbfs=-7.6)


def error_sound() -> list[int]:
    """The same voice, lower and falling: A3 then E3, with a longer hold, through a 1.8 kHz low-pass."""
    first = triangle_note(0.095, 220.00, attack=0.005, decay_tau=0.060)
    second = triangle_note(0.105, 164.81, attack=0.005, decay_tau=0.060)
    return to_pcm(fade_out(lowpass(mix([(0.000, first), (0.085, second)], seconds=0.190), 1800)), peak_dbfs=-7.6)


def write_wav(path: Path, samples: list[int]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(struct.pack(f"<{len(samples)}h", *samples))


def read_wav(path: Path) -> tuple[int, int, int, list[int]]:
    """Returns (channels, bytes per sample, sample rate, samples)."""
    with wave.open(str(path), "rb") as file:
        channels, width, rate, frames = file.getnchannels(), file.getsampwidth(), file.getframerate(), file.getnframes()
        data = file.readframes(frames)
    assert width == 2, f"{path.name}: {width * 8}-bit, must be 16-bit"
    return channels, width, rate, list(struct.unpack(f"<{len(data) // 2}h", data))


def zero_crossings_per_second(samples: list[int]) -> float:
    crossings = sum(1 for before, after in zip(samples, samples[1:]) if (before < 0) != (after < 0))
    return crossings / (len(samples) / RATE)


def check_file(path: Path) -> list[int]:
    """Checks the format and the limits of one file. Returns its samples."""
    channels, width, rate, samples = read_wav(path)
    seconds = len(samples) / rate
    peak = max(abs(value) for value in samples)
    peak_dbfs = 20 * math.log10(peak / FULL_SCALE)

    assert channels == 1, f"{path.name}: {channels} channels, must be mono"
    assert rate == RATE, f"{path.name}: {rate} Hz, must be {RATE} Hz"
    assert seconds <= MAX_SECONDS, f"{path.name}: {seconds * 1000:.1f} ms, limit {MAX_SECONDS * 1000:.0f} ms"
    assert peak <= MAX_PEAK_SAMPLE, f"{path.name}: peak {peak_dbfs:.2f} dBFS, limit {MAX_PEAK_DBFS} dBFS"
    assert abs(samples[0]) <= MAX_EDGE_SAMPLE, f"{path.name}: first sample {samples[0]} is not near zero (click)"
    assert abs(samples[-1]) <= MAX_EDGE_SAMPLE, f"{path.name}: last sample {samples[-1]} is not near zero (click)"

    print(f"{path.name}: {seconds * 1000:.1f} ms, peak {peak_dbfs:.2f} dBFS, {rate} Hz, {width * 8}-bit, mono, {path.stat().st_size} bytes")
    return samples


def main() -> int:
    saved_path = OUT_DIR / "saved.wav"
    error_path = OUT_DIR / "error.wav"
    mark_path = OUT_DIR / "mark.wav"
    if "--check" not in sys.argv[1:]:
        write_wav(saved_path, saved_sound())
        write_wav(error_path, error_sound())
        write_wav(mark_path, saved_sound(MARK_PITCH))

    try:
        saved = check_file(saved_path)
        error = check_file(error_path)
        mark = check_file(mark_path)
        ratio = zero_crossings_per_second(saved) / zero_crossings_per_second(error)
        assert ratio >= MIN_PITCH_RATIO, f"the two sounds are too similar: pitch ratio {ratio:.2f}, minimum {MIN_PITCH_RATIO}"
        print(f"pitch ratio saved/error (zero crossings): {ratio:.2f}, minimum {MIN_PITCH_RATIO}")
        mark_ratio = zero_crossings_per_second(mark) / zero_crossings_per_second(saved)
        assert mark_ratio >= MIN_MARK_RATIO, f"the mark sound is too close to the save sound: pitch ratio {mark_ratio:.2f}, minimum {MIN_MARK_RATIO}"
        print(f"pitch ratio mark/saved (zero crossings): {mark_ratio:.2f}, minimum {MIN_MARK_RATIO}")
    except (AssertionError, FileNotFoundError, wave.Error) as problem:
        print(f"FAIL: {problem}")
        return 1
    print("PASS: the 3 sounds are inside the length and peak limits")
    return 0


if __name__ == "__main__":
    sys.exit(main())
