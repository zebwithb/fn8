"""Makes the two fn8 confirmation sounds and checks them.

Output:
    assets/sounds/saved.wav   soft and positive: two short bell notes that go up
    assets/sounds/error.wav   clearly different: two low hollow pulses that go down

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

OUT_DIR = Path(__file__).resolve().parents[2] / "assets" / "sounds"


def raised_cosine(position: float) -> float:
    """Smooth step from 0 to 1 for a position from 0 to 1."""
    return 0.5 - 0.5 * math.cos(math.pi * min(max(position, 0.0), 1.0))


def note(
    seconds: float, frequency: float, harmonics: list[tuple[int, float]], attack: float, release: float, decay_tau: float | None
) -> list[float]:
    """One note: a sum of harmonics with a smooth attack, an optional decay and a smooth release."""
    count = round(seconds * RATE)
    samples = []
    for index in range(count):
        time = index / RATE
        value = sum(level * math.sin(2 * math.pi * frequency * number * time) for number, level in harmonics)
        envelope = raised_cosine(time / attack) * raised_cosine((seconds - time) / release)
        if decay_tau is not None:
            envelope *= math.exp(-time / decay_tau)
        samples.append(value * envelope)
    return samples


def mix(parts: list[tuple[float, list[float]]], seconds: float) -> list[float]:
    """Adds notes into one buffer. Each part is (start time in seconds, samples)."""
    buffer = [0.0] * round(seconds * RATE)
    for start, samples in parts:
        offset = round(start * RATE)
        for index, value in enumerate(samples):
            buffer[offset + index] += value
    return buffer


def to_pcm(samples: list[float]) -> list[int]:
    """Scales the buffer so that its peak is at TARGET_PEAK_DBFS, as 16-bit integers."""
    peak = max(abs(value) for value in samples)
    scale = FULL_SCALE * 10 ** (TARGET_PEAK_DBFS / 20) / peak
    return [round(value * scale) for value in samples]


def saved_sound() -> list[int]:
    """A5 then E6 (a rising fifth). A sine with a weak octave gives a soft bell tone."""
    bell = [(1, 1.0), (2, 0.22)]
    first = note(0.100, 880.00, bell, attack=0.006, release=0.030, decay_tau=0.050)
    second = note(0.110, 1318.51, bell, attack=0.006, release=0.040, decay_tau=0.055)
    return to_pcm(mix([(0.000, first), (0.070, second)], seconds=0.180))


def error_sound() -> list[int]:
    """D#4 then A#3 (a falling fourth) as two separate pulses. Odd harmonics give a hollow tone."""
    hollow = [(1, 1.0), (3, 0.30), (5, 0.14)]
    first = note(0.080, 311.13, hollow, attack=0.004, release=0.012, decay_tau=None)
    second = note(0.090, 233.08, hollow, attack=0.004, release=0.016, decay_tau=None)
    return to_pcm(mix([(0.000, first), (0.100, second)], seconds=0.190))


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
    if "--check" not in sys.argv[1:]:
        write_wav(saved_path, saved_sound())
        write_wav(error_path, error_sound())

    try:
        saved = check_file(saved_path)
        error = check_file(error_path)
        ratio = zero_crossings_per_second(saved) / zero_crossings_per_second(error)
        assert ratio >= MIN_PITCH_RATIO, f"the two sounds are too similar: pitch ratio {ratio:.2f}, minimum {MIN_PITCH_RATIO}"
        print(f"pitch ratio saved/error (zero crossings): {ratio:.2f}, minimum {MIN_PITCH_RATIO}")
    except (AssertionError, FileNotFoundError, wave.Error) as problem:
        print(f"FAIL: {problem}")
        return 1
    print("PASS: both sounds are inside the length and peak limits")
    return 0


if __name__ == "__main__":
    sys.exit(main())
