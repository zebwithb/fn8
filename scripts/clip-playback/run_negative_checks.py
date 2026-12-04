"""Generates 3 invalid MP4 clips in scratch/clip-playback/ with ffmpeg and verifies
that scripts/check_clip_playback.py rejects each one for its specific reason:

1. bad_no_faststart.mp4 : stream copy without +faststart -> fails mp4_faststart
2. bad_hevc.mp4         : HEVC video instead of H.264    -> fails ffprobe_video_codec
3. bad_over_limit.mp4   : valid clip larger than limit   -> fails file_size

Usage:
    python scripts/clip-playback/run_negative_checks.py <good.mp4> [--limit-bytes 20000000] [--keep]
"""

from __future__ import annotations

import argparse
import math
import os
import shutil
import subprocess
import sys
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
CHECK_SCRIPT = REPO_ROOT / "scripts" / "check_clip_playback.py"
SCRATCH_DIR = REPO_ROOT / "scratch" / "clip-playback"
DEFAULT_FFMPEG_DIR = "ffmpeg-8.1.3-lgpl-shared-20261130"
DEFAULT_LIMIT_BYTES = 20_000_000


def default_ffmpeg_path() -> Path:
    local_app_data = os.environ.get("LOCALAPPDATA")
    if local_app_data:
        candidate = Path(local_app_data) / "fn8-dev" / DEFAULT_FFMPEG_DIR / "bin" / "ffmpeg.exe"
        if candidate.is_file():
            return candidate
    found = shutil.which("ffmpeg")
    if found:
        return Path(found)
    return Path(local_app_data or ".") / "fn8-dev" / DEFAULT_FFMPEG_DIR / "bin" / "ffmpeg.exe"


def run_ffmpeg(ffmpeg: Path, args: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(ffmpeg), "-hide_banner", "-loglevel", "error", "-y", *args],
        capture_output=True,
        text=True,
        timeout=120,
    )


def make_no_faststart(ffmpeg: Path, src: Path, dst: Path) -> None:
    proc = run_ffmpeg(ffmpeg, ["-i", str(src), "-c", "copy", str(dst)])
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg no-faststart failed: {proc.stderr.strip()}")


def make_hevc(ffmpeg: Path, src: Path, dst: Path) -> str:
    # Try GPU HEVC first, then Windows Media Foundation HEVC, then software libkvazaar.
    candidates = [
        ("hevc_nvenc", ["-c:v", "hevc_nvenc", "-preset", "p4", "-b:v", "4M"]),
        ("hevc_mf", ["-c:v", "hevc_mf", "-b:v", "4M"]),
        ("libkvazaar", ["-c:v", "libkvazaar", "-b:v", "4M"]),
    ]
    errors: list[str] = []
    for name, codec_args in candidates:
        proc = run_ffmpeg(
            ffmpeg,
            [
                "-i",
                str(src),
                "-t",
                "4",
                *codec_args,
                "-pix_fmt",
                "yuv420p",
                "-color_primaries",
                "bt709",
                "-color_trc",
                "bt709",
                "-colorspace",
                "bt709",
                "-color_range",
                "tv",
                "-c:a",
                "copy",
                "-movflags",
                "+faststart",
                str(dst),
            ],
        )
        if proc.returncode == 0 and dst.is_file() and dst.stat().st_size > 0:
            return name
        errors.append(f"{name}: {proc.stderr.strip()}")
    raise RuntimeError("all HEVC encoders failed: " + "; ".join(errors))


def make_over_limit(ffmpeg: Path, src: Path, dst: Path, limit_bytes: int) -> None:
    src_size = src.stat().st_size
    if src_size <= 0:
        raise RuntimeError(f"source clip is empty: {src}")
    # Loop the valid stream enough times so the copy exceeds limit_bytes while staying valid.
    copies_needed = max(2, math.ceil((limit_bytes + 512_000) / src_size))
    stream_loop = copies_needed - 1
    proc = run_ffmpeg(
        ffmpeg,
        [
            "-stream_loop",
            str(stream_loop),
            "-i",
            str(src),
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            str(dst),
        ],
    )
    if proc.returncode != 0:
        raise RuntimeError(f"ffmpeg over-limit copy failed: {proc.stderr.strip()}")
    if dst.stat().st_size <= limit_bytes:
        raise RuntimeError(
            f"generated over-limit file is only {dst.stat().st_size} bytes (limit {limit_bytes})"
        )


def parse_check_lines(output: str) -> dict[str, tuple[str, str]]:
    parsed: dict[str, tuple[str, str]] = {}
    for line in output.splitlines():
        if line.startswith(("PASS ", "FAIL ")):
            status, rest = line.split(" ", 1)
            if ":" in rest:
                name, detail = rest.split(":", 1)
                parsed[name.strip()] = (status, detail.strip())
    return parsed


def verify_negative_case(
    label: str,
    clip_path: Path,
    limit_bytes: int,
    expected_fail_check: str,
    expected_substring: str,
    must_pass_other_checks: bool,
) -> bool:
    proc = subprocess.run(
        [
            sys.executable,
            str(CHECK_SCRIPT),
            str(clip_path),
            "--limit-bytes",
            str(limit_bytes),
        ],
        capture_output=True,
        text=True,
        timeout=90,
    )
    results = parse_check_lines(proc.stdout)
    failed_checks = {k: v[1] for k, v in results.items() if v[0] == "FAIL"}

    ok = True
    reasons: list[str] = []

    if proc.returncode == 0:
        ok = False
        reasons.append("check_clip_playback.py exited 0 instead of failing")

    if expected_fail_check not in failed_checks:
        ok = False
        reasons.append(
            f"expected '{expected_fail_check}' to fail, but failed checks were: {sorted(failed_checks)}"
        )
    else:
        detail = failed_checks[expected_fail_check]
        if expected_substring.lower() not in detail.lower():
            ok = False
            reasons.append(
                f"'{expected_fail_check}' detail {detail!r} did not contain {expected_substring!r}"
            )

    if must_pass_other_checks:
        unexpected = {k: v for k, v in failed_checks.items() if k != expected_fail_check}
        if unexpected:
            ok = False
            reasons.append(f"unexpected additional failures: {unexpected}")

    if ok:
        print(
            f"PASS negative_{label}: rejected with exit={proc.returncode}, "
            f"{expected_fail_check}='{failed_checks[expected_fail_check]}' "
            f"(failed checks: {', '.join(sorted(failed_checks))})"
        )
    else:
        print(f"FAIL negative_{label}: {'; '.join(reasons)}")
        print(proc.stdout)
        if proc.stderr:
            print(proc.stderr)
    return ok


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build 3 bad MP4 clips in scratch/clip-playback/ and confirm check_clip_playback.py rejects each for the right reason."
    )
    parser.add_argument("source", type=Path, help="Valid H.264 MP4 clip used as input.")
    parser.add_argument(
        "--limit-bytes",
        type=int,
        default=DEFAULT_LIMIT_BYTES,
        help=f"Size limit in bytes (default: {DEFAULT_LIMIT_BYTES}).",
    )
    parser.add_argument(
        "--ffmpeg",
        type=Path,
        default=default_ffmpeg_path(),
        help="Path to ffmpeg.exe.",
    )
    parser.add_argument(
        "--keep",
        action="store_true",
        help="Keep the generated bad files in scratch/clip-playback/ after verification.",
    )
    args = parser.parse_args(argv)

    if not args.source.is_file():
        print(f"FAIL setup: source clip not found: {args.source}")
        return 1
    if not args.ffmpeg.is_file():
        print(f"FAIL setup: ffmpeg not found at {args.ffmpeg}")
        return 1

    SCRATCH_DIR.mkdir(parents=True, exist_ok=True)
    no_faststart_path = SCRATCH_DIR / "bad_no_faststart.mp4"
    hevc_path = SCRATCH_DIR / "bad_hevc.mp4"
    over_limit_path = SCRATCH_DIR / "bad_over_limit.mp4"
    generated = [no_faststart_path, hevc_path, over_limit_path]

    all_ok = True
    try:
        make_no_faststart(args.ffmpeg, args.source, no_faststart_path)
        hevc_encoder = make_hevc(args.ffmpeg, args.source, hevc_path)
        make_over_limit(args.ffmpeg, args.source, over_limit_path, args.limit_bytes)
        print(
            f"INFO setup: built 3 bad clips in {SCRATCH_DIR} "
            f"(hevc encoder={hevc_encoder}, over-limit size={over_limit_path.stat().st_size:,} B)"
        )

        all_ok &= verify_negative_case(
            label="no_faststart",
            clip_path=no_faststart_path,
            limit_bytes=args.limit_bytes,
            expected_fail_check="mp4_faststart",
            expected_substring="mdat before moov",
            must_pass_other_checks=True,
        )
        all_ok &= verify_negative_case(
            label="hevc",
            clip_path=hevc_path,
            limit_bytes=args.limit_bytes,
            expected_fail_check="ffprobe_video_codec",
            expected_substring="hevc",
            must_pass_other_checks=False,
        )
        all_ok &= verify_negative_case(
            label="over_limit",
            clip_path=over_limit_path,
            limit_bytes=args.limit_bytes,
            expected_fail_check="file_size",
            expected_substring="limit",
            must_pass_other_checks=True,
        )
    finally:
        if not args.keep:
            for path in generated:
                if path.exists():
                    path.unlink()

    return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
