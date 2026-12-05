"""Automatic clip playback check (Discord preview proxy) for fn8.

Checks that one or more MP4 clips meet Discord format rules (via ffprobe and
ISO-BMFF box inspection) and actually play in headless Microsoft Edge
(Playwright ``channel="msedge"``) with muted video and in-memory
``OfflineAudioContext`` audio decoding (no visible window, no audio output).

Video formats: H.264 (High profile or lower, level 5.1 or lower) or AV1 (Main
profile). Both must be 8-bit 4:2:0 (``yuv420p``) with BT.709 color tags.

Usage:
    python scripts/check_clip_playback.py <mp4>... [--limit-bytes 20000000] [--expect-tone-at 2.0]

Exit code 0 only if every check on every clip passes.
"""

from __future__ import annotations

import argparse
import functools
import http.server
import json
import math
import os
import re
import shutil
import socketserver
import struct
import subprocess
import sys
import threading
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
PLAYER_HTML = SCRIPT_DIR / "clip-playback" / "player.html"
DEFAULT_FFMPEG_DIR = "ffmpeg-8.1.3-lgpl-shared-20261130"
DEFAULT_LIMIT_BYTES = 20_000_000

ALLOWED_H264_PROFILES = {
    "Constrained Baseline",
    "Baseline",
    "Main",
    "Extended",
    "High",
}
MAX_H264_LEVEL = 51  # Level 5.1
ALLOWED_VIDEO_CODECS = ("h264", "av1")
# AV1 Main profile: 8-bit and 10-bit 4:2:0. The pix_fmt check below keeps 8-bit only.
ALLOWED_AV1_PROFILES = {"Main"}
MAX_DURATION_DIFF_S = 0.1
MIN_ADVANCE_S = 1.5
MIN_VIDEO_FRAMES = 60
MIN_TONE_DELTA_DB = 20.0
MIN_TONE_RMS = 1e-4
PLAY_DURATION_MS = 2000
READY_TIMEOUT_MS = 10000


@dataclass
class CheckResult:
    name: str
    passed: bool
    detail: str


def default_ffprobe_path() -> Path:
    local_app_data = os.environ.get("LOCALAPPDATA")
    if local_app_data:
        candidate = Path(local_app_data) / "fn8-dev" / DEFAULT_FFMPEG_DIR / "bin" / "ffprobe.exe"
        if candidate.is_file():
            return candidate
    found = shutil.which("ffprobe")
    if found:
        return Path(found)
    return Path(local_app_data or ".") / "fn8-dev" / DEFAULT_FFMPEG_DIR / "bin" / "ffprobe.exe"


def parse_top_level_boxes(path: Path) -> list[str]:
    """Parses top-level ISO-BMFF box FourCCs without loading media data into RAM."""
    boxes: list[str] = []
    file_size = path.stat().st_size
    offset = 0
    with path.open("rb") as fh:
        while offset + 8 <= file_size:
            fh.seek(offset)
            header = fh.read(8)
            if len(header) < 8:
                break
            size32, fourcc_bytes = struct.unpack(">I4s", header)
            if size32 == 1:
                ext = fh.read(8)
                if len(ext) < 8:
                    raise ValueError(f"truncated 64-bit box header at offset {offset}")
                box_size = struct.unpack(">Q", ext)[0]
                if box_size < 16:
                    raise ValueError(f"invalid 64-bit box size {box_size} at offset {offset}")
            elif size32 == 0:
                box_size = file_size - offset
            else:
                if size32 < 8:
                    raise ValueError(f"invalid box size {size32} at offset {offset}")
                box_size = size32
            fourcc = fourcc_bytes.decode("latin-1")
            boxes.append(fourcc)
            offset += box_size
    if offset != file_size:
        raise ValueError(f"MP4 boxes end at {offset}, file size is {file_size}")
    return boxes


def parse_rate(raw: str | None) -> float | None:
    if not raw or raw in ("0/0", "N/A"):
        return None
    try:
        frac = Fraction(raw)
        if frac.denominator == 0:
            return None
        return float(frac)
    except (ValueError, ZeroDivisionError):
        return None


def run_ffprobe(ffprobe: Path, args: list[str]) -> dict[str, Any]:
    cmd = [str(ffprobe), "-v", "error", "-print_format", "json", *args]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        err = proc.stderr.strip() or f"exit code {proc.returncode}"
        raise RuntimeError(f"ffprobe failed: {err}")
    return json.loads(proc.stdout or "{}")


class _QuietHandler(http.server.BaseHTTPRequestHandler):
    """Serves player.html and the active MP4 over 127.0.0.1 with HTTP Range support."""

    def __init__(self, *args: Any, state: dict[str, Path], **kwargs: Any) -> None:
        self._state = state
        super().__init__(*args, **kwargs)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        return

    def do_HEAD(self) -> None:
        self._serve(send_body=False)

    def do_GET(self) -> None:
        self._serve(send_body=True)

    def _serve(self, send_body: bool) -> None:
        route = self.path.split("?", 1)[0]
        if route == "/player.html":
            data = PLAYER_HTML.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            if send_body:
                self.wfile.write(data)
            return

        if route == "/clip.mp4":
            clip_path = self._state.get("clip")
            if not clip_path or not clip_path.is_file():
                self.send_error(404, "clip not found")
                return
            self._serve_file_with_ranges(clip_path, "video/mp4", send_body)
            return

        self.send_error(404, "not found")

    def _serve_file_with_ranges(self, path: Path, content_type: str, send_body: bool) -> None:
        total = path.stat().st_size
        range_header = self.headers.get("Range")
        start = 0
        end = total - 1
        status = 200

        if range_header:
            match = re.fullmatch(r"bytes=(\d*)-(\d*)", range_header.strip())
            if match:
                raw_start, raw_end = match.groups()
                if raw_start and raw_end:
                    start = int(raw_start)
                    end = min(int(raw_end), total - 1)
                elif raw_start:
                    start = int(raw_start)
                    end = total - 1
                elif raw_end:
                    suffix = int(raw_end)
                    start = max(0, total - suffix)
                    end = total - 1
                if start >= total or start > end:
                    self.send_response(416)
                    self.send_header("Content-Range", f"bytes */{total}")
                    self.end_headers()
                    return
                status = 206

        length = max(0, end - start + 1)
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(length))
        if status == 206:
            self.send_header("Content-Range", f"bytes {start}-{end}/{total}")
        self.end_headers()

        if not send_body or length == 0:
            return

        chunk_size = 256 * 1024
        remaining = length
        with path.open("rb") as fh:
            fh.seek(start)
            while remaining > 0:
                chunk = fh.read(min(chunk_size, remaining))
                if not chunk:
                    break
                try:
                    self.wfile.write(chunk)
                except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                    break
                remaining -= len(chunk)


class _LoopbackServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def start_local_server(state: dict[str, Path]) -> tuple[_LoopbackServer, threading.Thread, str]:
    handler = functools.partial(_QuietHandler, state=state)
    server = _LoopbackServer(("127.0.0.1", 0), handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, thread, f"http://127.0.0.1:{port}"


def check_ffprobe_and_container(
    path: Path,
    ffprobe: Path,
    limit_bytes: int,
    expect_tone_at: float | None,
) -> tuple[list[CheckResult], float | None, bool]:
    """Runs file size, box order, and ffprobe stream/packet checks.

    Returns ``(results, ffprobe_duration_s, has_audio_stream)``.
    """
    results: list[CheckResult] = []

    if not path.is_file():
        results.append(CheckResult("file_exists", False, f"file not found: {path}"))
        return results, None, False

    size_bytes = path.stat().st_size
    results.append(
        CheckResult(
            "file_size",
            size_bytes <= limit_bytes,
            f"{size_bytes:,} bytes (limit {limit_bytes:,} bytes)",
        )
    )

    try:
        boxes = parse_top_level_boxes(path)
        has_moov = "moov" in boxes
        has_mdat = "mdat" in boxes
        moov_before_mdat = has_moov and has_mdat and boxes.index("moov") < boxes.index("mdat")
        box_list = ", ".join(boxes)
        if moov_before_mdat:
            detail = f"moov before mdat (boxes: {box_list})"
        elif not has_moov or not has_mdat:
            detail = f"missing moov or mdat (boxes: {box_list})"
        else:
            detail = f"mdat before moov (not +faststart; boxes: {box_list})"
        results.append(CheckResult("mp4_faststart", moov_before_mdat, detail))
    except Exception as exc:
        results.append(CheckResult("mp4_faststart", False, f"box parse error: {exc}"))

    try:
        probe = run_ffprobe(ffprobe, ["-show_format", "-show_streams", str(path)])
    except Exception as exc:
        results.append(CheckResult("ffprobe_open", False, str(exc)))
        return results, None, False

    streams = probe.get("streams", [])
    fmt = probe.get("format", {})
    video_streams = [s for s in streams if s.get("codec_type") == "video"]
    audio_streams = [s for s in streams if s.get("codec_type") == "audio"]

    ffprobe_duration: float | None = None
    raw_fmt_dur = fmt.get("duration")
    if raw_fmt_dur is not None:
        try:
            ffprobe_duration = float(raw_fmt_dur)
        except ValueError:
            ffprobe_duration = None

    if not video_streams:
        results.append(CheckResult("ffprobe_video_codec", False, "no video stream found"))
        return results, ffprobe_duration, bool(audio_streams)

    v = video_streams[0]
    if ffprobe_duration is None and v.get("duration") is not None:
        try:
            ffprobe_duration = float(v["duration"])
        except ValueError:
            ffprobe_duration = None

    codec = str(v.get("codec_name", ""))
    results.append(
        CheckResult(
            "ffprobe_video_codec",
            codec in ALLOWED_VIDEO_CODECS,
            f"codec={codec} (expected h264 or av1)",
        )
    )

    profile = str(v.get("profile", ""))
    raw_level = v.get("level")
    level_int = int(raw_level) if isinstance(raw_level, (int, float)) else -1

    if codec == "h264":
        results.append(
            CheckResult(
                "ffprobe_video_profile",
                profile in ALLOWED_H264_PROFILES,
                f"profile={profile!r} (allowed: High or lower)",
            )
        )
        level_ok = 0 < level_int <= MAX_H264_LEVEL
        level_str = f"{level_int / 10:.1f} ({level_int})" if level_int > 0 else str(raw_level)
        results.append(
            CheckResult(
                "ffprobe_video_level",
                level_ok,
                f"level={level_str} (max 5.1 / {MAX_H264_LEVEL})",
            )
        )
    elif codec == "av1":
        results.append(
            CheckResult(
                "ffprobe_video_profile",
                profile in ALLOWED_AV1_PROFILES,
                f"profile={profile!r} (allowed: Main)",
            )
        )
    else:
        results.append(
            CheckResult(
                "ffprobe_video_profile",
                False,
                f"requires h264 or av1 (got codec={codec}, profile={profile!r})",
            )
        )

    pix_fmt = str(v.get("pix_fmt", ""))
    results.append(
        CheckResult(
            "ffprobe_video_pix_fmt",
            pix_fmt == "yuv420p",
            f"pix_fmt={pix_fmt!r} (expected 'yuv420p')",
        )
    )

    primaries = str(v.get("color_primaries", ""))
    trc = str(v.get("color_transfer", ""))
    space = str(v.get("color_space", ""))
    color_range = str(v.get("color_range", ""))
    bt709_ok = primaries == "bt709" and trc == "bt709" and space == "bt709"
    results.append(
        CheckResult(
            "ffprobe_video_bt709",
            bt709_ok,
            f"primaries={primaries or 'unknown'}, transfer={trc or 'unknown'}, space={space or 'unknown'}, range={color_range or 'unknown'}",
        )
    )

    # Constant frame rate check: compare avg_frame_rate vs r_frame_rate and sample packet durations.
    r_fps = parse_rate(v.get("r_frame_rate"))
    avg_fps = parse_rate(v.get("avg_frame_rate"))
    rate_match = (
        r_fps is not None
        and avg_fps is not None
        and r_fps > 0
        and abs(avg_fps - r_fps) / r_fps <= 0.01
    )

    # Also probe packets for first-keyframe and packet-level CFR check.
    first_kf_ok = False
    first_kf_detail = "no video packets"
    pkt_cfr_ok = True
    pkt_cfr_note = ""
    try:
        pkt_data = run_ffprobe(
            ffprobe,
            [
                "-select_streams",
                "v:0",
                "-show_packets",
                "-show_entries",
                "packet=flags,dts,duration,duration_time",
                "-read_intervals",
                "%+#120",
                str(path),
            ],
        )
        pkts = pkt_data.get("packets", [])
        if pkts:
            flags0 = str(pkts[0].get("flags", ""))
            first_kf_ok = "K" in flags0
            first_kf_detail = f"packet[0] flags={flags0!r}"

            durs = [int(p["duration"]) for p in pkts if "duration" in p and p["duration"] is not None]
            if len(durs) >= 2:
                unique_durs = sorted(set(durs))
                # Allow +-1 tick rounding in MP4 timescale if present, reject VFR spread.
                spread = max(unique_durs) - min(unique_durs)
                pkt_cfr_ok = spread <= 1
                pkt_cfr_note = f", packet durations={unique_durs[:5]}"
    except Exception as exc:
        first_kf_detail = f"packet probe error: {exc}"
        pkt_cfr_ok = False

    cfr_ok = rate_match and pkt_cfr_ok
    cfr_detail = (
        f"r_frame_rate={v.get('r_frame_rate')} ({r_fps:.3f} fps), "
        f"avg_frame_rate={v.get('avg_frame_rate')} ({avg_fps:.3f} fps){pkt_cfr_note}"
        if r_fps is not None and avg_fps is not None
        else f"r_frame_rate={v.get('r_frame_rate')}, avg_frame_rate={v.get('avg_frame_rate')}"
    )
    results.append(CheckResult("ffprobe_video_cfr", cfr_ok, cfr_detail))
    results.append(CheckResult("ffprobe_first_keyframe", first_kf_ok, first_kf_detail))

    has_audio = bool(audio_streams)
    if not has_audio:
        if expect_tone_at is not None:
            results.append(
                CheckResult(
                    "ffprobe_audio",
                    False,
                    f"no audio track (tone expected at {expect_tone_at:.2f} s)",
                )
            )
        else:
            results.append(CheckResult("ffprobe_audio", True, "no audio track"))
    else:
        a = audio_streams[0]
        a_codec = str(a.get("codec_name", ""))
        a_profile = str(a.get("profile", ""))
        try:
            a_sr = int(a.get("sample_rate", 0))
        except ValueError:
            a_sr = 0
        try:
            a_ch = int(a.get("channels", 0))
        except ValueError:
            a_ch = 0
        audio_ok = (
            a_codec == "aac"
            and a_profile == "LC"
            and a_sr == 48_000
            and a_ch in (1, 2)
        )
        results.append(
            CheckResult(
                "ffprobe_audio",
                audio_ok,
                f"codec={a_codec}, profile={a_profile}, sample_rate={a_sr} Hz, channels={a_ch}",
            )
        )

    return results, ffprobe_duration, has_audio


def check_browser(
    page: Any,
    edge_version: str,
    base_url: str,
    clip_state: dict[str, Path],
    path: Path,
    ffprobe_duration: float | None,
    has_audio: bool,
    expect_tone_at: float | None,
) -> list[CheckResult]:
    results: list[CheckResult] = []
    if not path.is_file():
        return results

    clip_state["clip"] = path.resolve()
    # Cache-bust query string ensures each clip gets a fresh load in Chromium.
    clip_url = f"{base_url}/clip.mp4?id={abs(hash((str(path.resolve()), path.stat().st_mtime_ns)))}"

    page.goto(f"{base_url}/player.html", wait_until="load")

    video_res = page.evaluate(
        "([url, opts]) => window.fn8Check.checkVideo(url, opts)",
        [clip_url, {"readyTimeoutMs": READY_TIMEOUT_MS, "playMs": PLAY_DURATION_MS}],
    )

    err = video_res.get("error")
    ready_state = int(video_res.get("readyState", 0))
    ready_reason = video_res.get("readyReason", "")
    vw = int(video_res.get("videoWidth", 0))
    vh = int(video_res.get("videoHeight", 0))
    load_ok = err is None and ready_state >= 2 and vw > 0 and vh > 0
    if err is not None:
        load_detail = f"MediaError {err.get('name')} ({err.get('code')}): {err.get('message')}"
    else:
        load_detail = (
            f"Edge {edge_version}, readyState={ready_state} ({ready_reason}), "
            f"video={vw}x{vh}"
        )
    results.append(CheckResult("browser_load", load_ok, load_detail))

    browser_dur = video_res.get("duration")
    if browser_dur is None or ffprobe_duration is None:
        results.append(
            CheckResult(
                "browser_duration",
                False,
                f"browser={browser_dur}, ffprobe={ffprobe_duration}",
            )
        )
    else:
        diff = abs(float(browser_dur) - float(ffprobe_duration))
        results.append(
            CheckResult(
                "browser_duration",
                diff <= MAX_DURATION_DIFF_S,
                f"browser={float(browser_dur):.3f} s, ffprobe={float(ffprobe_duration):.3f} s, diff={diff:.3f} s (max {MAX_DURATION_DIFF_S:.1f} s)",
            )
        )

    advance = float(video_res.get("advanceSec", 0.0))
    total_frames = int(video_res.get("totalVideoFrames", 0))
    dropped_frames = int(video_res.get("droppedVideoFrames", 0))
    play_err = video_res.get("playError")
    playback_ok = (
        err is None
        and play_err is None
        and bool(video_res.get("played"))
        and advance >= MIN_ADVANCE_S
        and total_frames >= MIN_VIDEO_FRAMES
    )
    play_detail = (
        f"advance={advance:.3f} s (min {MIN_ADVANCE_S:.1f} s), "
        f"totalVideoFrames={total_frames} (min {MIN_VIDEO_FRAMES}), "
        f"droppedVideoFrames={dropped_frames}"
    )
    if play_err:
        play_detail += f", playError={play_err}"
    results.append(CheckResult("browser_playback", playback_ok, play_detail))

    if not has_audio:
        if expect_tone_at is not None:
            results.append(
                CheckResult(
                    "browser_audio_decode",
                    False,
                    f"no audio track (tone expected at {expect_tone_at:.2f} s)",
                )
            )
        else:
            results.append(CheckResult("browser_audio_decode", True, "no audio track"))
    else:
        audio_res = page.evaluate(
            "([url, toneAt]) => window.fn8Check.checkAudio(url, toneAt)",
            [clip_url, expect_tone_at],
        )
        if not audio_res.get("ok"):
            results.append(
                CheckResult(
                    "browser_audio_decode",
                    False,
                    str(audio_res.get("error", "OfflineAudioContext decode failed")),
                )
            )
        else:
            sr = int(audio_res.get("sampleRate", 0))
            ch = int(audio_res.get("numberOfChannels", 0))
            dur = float(audio_res.get("duration", 0.0))
            length = int(audio_res.get("length", 0))
            decode_ok = length > 0 and ch > 0 and sr > 0
            results.append(
                CheckResult(
                    "browser_audio_decode",
                    decode_ok,
                    f"decoded via OfflineAudioContext: {sr} Hz, {ch} ch, {dur:.3f} s ({length} frames)",
                )
            )

            tone = audio_res.get("toneCheck")
            if tone is not None:
                rms_before = float(tone["rmsBefore"])
                rms_after = float(tone["rmsAfter"])
                samples_before = int(tone["samplesBefore"])
                samples_after = int(tone["samplesAfter"])
                raw_delta = tone["deltaDb"]
                delta_db = float(raw_delta) if raw_delta is not None else float("-inf")
                tone_ok = (
                    samples_before > 0
                    and samples_after > 0
                    and rms_after >= MIN_TONE_RMS
                    and not math.isnan(delta_db)
                    and delta_db >= MIN_TONE_DELTA_DB
                )
                delta_label = f"{delta_db:.1f} dB" if math.isfinite(delta_db) else str(delta_db)
                results.append(
                    CheckResult(
                        "browser_audio_tone",
                        tone_ok,
                        f"tone at {tone['expectToneAt']:.2f} s: "
                        f"rms(<{tone['beforeEnd']:.2f}s)={rms_before:.6f}, "
                        f"rms(>{tone['afterStart']:.2f}s)={rms_after:.6f}, "
                        f"delta={delta_label} (min {MIN_TONE_DELTA_DB:.1f} dB)",
                    )
                )

    return results


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Check that fn8 MP4 clips satisfy Discord format rules and play in headless Edge."
    )
    parser.add_argument("clips", nargs="+", type=Path, help="MP4 clip file(s) to check.")
    parser.add_argument(
        "--limit-bytes",
        type=int,
        default=DEFAULT_LIMIT_BYTES,
        help=f"Maximum allowed file size in bytes (default: {DEFAULT_LIMIT_BYTES}).",
    )
    parser.add_argument(
        "--expect-tone-at",
        type=float,
        default=None,
        help="Optional timestamp in seconds where a test tone begins (checks >= 20 dB RMS jump across +-0.1 s).",
    )
    parser.add_argument(
        "--ffprobe",
        type=Path,
        default=default_ffprobe_path(),
        help="Path to ffprobe.exe (defaults to the pinned fn8-dev build).",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)

    if not args.ffprobe.is_file():
        print(f"FAIL setup: ffprobe not found at {args.ffprobe}")
        return 1
    if not PLAYER_HTML.is_file():
        print(f"FAIL setup: player page not found at {PLAYER_HTML}")
        return 1

    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        print("FAIL setup: Python package 'playwright' is not installed")
        return 1

    clip_state: dict[str, Path] = {}
    server, _thread, base_url = start_local_server(clip_state)
    all_passed = True

    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(
                channel="msedge",
                headless=True,
                args=[
                    "--mute-audio",
                    "--autoplay-policy=no-user-gesture-required",
                ],
            )
            try:
                edge_version = browser.version
                print(f"INFO browser: Microsoft Edge {edge_version} (headless, --mute-audio)")

                context = browser.new_context()
                page = context.new_page()
                page.set_default_timeout(20_000)

                # Block any accidental external network request; allow loopback only.
                def _guard_route(route: Any) -> None:
                    if route.request.url.startswith(base_url):
                        route.continue_()
                    else:
                        route.abort()

                page.route("**/*", _guard_route)

                for clip_path in args.clips:
                    print(f"== {clip_path}")
                    checks, ffprobe_duration, has_audio = check_ffprobe_and_container(
                        clip_path,
                        args.ffprobe,
                        args.limit_bytes,
                        args.expect_tone_at,
                    )
                    checks.extend(
                        check_browser(
                            page,
                            edge_version,
                            base_url,
                            clip_state,
                            clip_path,
                            ffprobe_duration,
                            has_audio,
                            args.expect_tone_at,
                        )
                    )
                    for item in checks:
                        status = "PASS" if item.passed else "FAIL"
                        print(f"{status} {item.name}: {item.detail}")
                        if not item.passed:
                            all_passed = False
                context.close()
            finally:
                browser.close()
    finally:
        server.shutdown()
        server.server_close()

    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
