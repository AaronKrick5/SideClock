#!/usr/bin/env python3
"""Measure the delay between two recordings of the same sound.

    python audio_offset.py a.wav b.mp3        two audio or video files
    python audio_offset.py stereo.wav         left channel against right channel

A positive offset means that the sound comes later in B (or right) than in A (or left).
Needs numpy (pip install numpy) and ffmpeg on the PATH.
Exit codes: 0 = offset found, 1 = error, 2 = no clear match.
"""

import argparse
import subprocess
import sys

import numpy as np

RATE = 16000  # Enough for matching; interpolation gives a resolution below one sample.
MIN_CONFIDENCE = 1.5


def decode(path, channels, start=0, duration=None, rate=RATE):
    """Decode a file with ffmpeg to float samples, one row per channel."""
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-ss", str(start)]
    if duration:
        cmd += ["-t", str(duration)]
    cmd += ["-i", path, "-map", "0:a:0", "-ac", str(channels), "-ar", str(rate), "-f", "f32le", "-"]
    try:
        result = subprocess.run(cmd, capture_output=True)
    except FileNotFoundError:
        raise ValueError("ffmpeg was not found; install it and make sure it is on the PATH")
    if result.returncode:
        raise ValueError(f"cannot read {path}: {result.stderr.decode(errors='replace').strip()}")
    audio = np.frombuffer(result.stdout, np.float32).reshape(-1, channels).T
    if audio.shape[1] < rate // 10:
        raise ValueError(f"{path}: less than 0.1 s of audio in the selected range")
    return audio


def find_offset(a, b, rate=RATE, max_offset=None):
    """Return (seconds that b is later than a, confidence, polarity inverted).

    Cross-correlation with a partly flattened spectrum: this sharpens the peak and makes
    level, tone and room differences between the sources matter less. Confidence is the
    height of the best peak divided by the best one elsewhere; 1 means a tie.
    """
    if min(np.ptp(a), np.ptp(b)) < 1e-5:
        raise ValueError("one of the sources is silent")
    size = 1 << (len(a) + len(b) - 1).bit_length()
    cross = np.fft.rfft(b - b.mean(), size) * np.conj(np.fft.rfft(a - a.mean(), size))
    magnitude = np.abs(cross)
    cross /= (magnitude + 1e-6 * magnitude.max()) ** 0.8
    corr = np.fft.irfft(cross, size)

    # Reorder so that index i is the lag i - before.
    before, after = len(a) - 1, len(b) - 1
    if max_offset is not None:
        limit = max(1, round(max_offset * rate))
        before, after = min(before, limit), min(after, limit)
    corr = np.concatenate((corr[size - before:], corr[: after + 1]))

    height = np.abs(corr)
    peak = int(height.argmax())
    lag = float(peak - before)
    if 0 < peak < len(height) - 1:  # Fit a parabola through the peak and its neighbours.
        left, mid, right = height[peak - 1 : peak + 2]
        curve = left - 2 * mid + right
        if curve:
            lag += 0.5 * (left - right) / curve

    guard = rate // 100  # Ignore 10 ms on each side: that is still the same peak.
    others = np.concatenate((height[: max(0, peak - guard)], height[peak + guard + 1 :]))
    confidence = height[peak] / others.max() if others.size and others.max() else float("inf")
    return lag / rate, float(confidence), bool(corr[peak] < 0)


def main():
    parser = argparse.ArgumentParser(
        description="Measure the delay between two recordings of the same sound.",
        epilog="With one file, its left and right channels are compared.",
    )
    parser.add_argument("a", help="reference audio or video file")
    parser.add_argument("b", nargs="?", help="file to compare with it")
    parser.add_argument("--max-offset", type=float, metavar="S", help="only look for offsets up to S seconds")
    parser.add_argument("--start", type=float, default=0, metavar="S", help="skip the first S seconds of each file")
    parser.add_argument("--duration", type=float, metavar="S", help="use only S seconds of each file")
    args = parser.parse_args()
    for name in ("max_offset", "duration"):
        value = getattr(args, name)
        if value is not None and value <= 0:
            parser.error(f"--{name.replace('_', '-')} must be more than 0")
    if args.start < 0:
        parser.error("--start must not be negative")

    try:
        if args.b:
            a = decode(args.a, 1, args.start, args.duration)[0]
            b = decode(args.b, 1, args.start, args.duration)[0]
            names = "A", "B"
        else:
            a, b = decode(args.a, 2, args.start, args.duration)
            if np.array_equal(a, b):
                raise ValueError("both channels are identical (mono file?); give a second file")
            names = "The left channel", "the right channel"
        offset, confidence, inverted = find_offset(a, b, max_offset=args.max_offset)
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1

    if confidence < MIN_CONFIDENCE:
        print(f"No clear match (best guess {offset * 1000:+.2f} ms, confidence {confidence:.1f}).")
        print("Use a longer recording, a sharp sound such as a clap, or --max-offset.")
        return 2
    first, second = names
    print(f"Offset: {offset * 1000:+.2f} ms (confidence {confidence:.1f})")
    if abs(offset) < 0.5 / RATE:
        print(f"{first} and {second} are in sync.")
    else:
        print(f"{first} is {'ahead of' if offset > 0 else 'behind'} {second} by {abs(offset) * 1000:.2f} ms.")
    if inverted:
        print("The polarity of one source is inverted.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
