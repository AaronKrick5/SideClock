#!/usr/bin/env python3
"""Measure the delay between two speakers with one microphone, live.

    python speaker_delay.py --left-right      one speaker is left, the other is right
    python speaker_delay.py                   both speakers play the same sound

Prefer --left-right where it fits: each speaker then gets its own noise, so echoes and small
delays are no problem. Otherwise set both speakers to a similar volume at the microphone, and
mute one as a check: a delay that is still shown is an echo in the room.

Plays a repeating noise and shows the delay about once a second until Ctrl+C, so that you can
adjust a delay setting and watch the result. If this computer does not feed the speakers:

    python speaker_delay.py --save test.wav   write the test sound, to play on repeat elsewhere
    python speaker_delay.py --no-play         only listen
    python speaker_delay.py --file rec.m4a    analyze a recording of the test sound

Use the same --left-right choice for --save and for the measurement.
Needs numpy and sounddevice (pip install numpy sounddevice). --file also needs ffmpeg.
"""

import argparse
import sys
import threading
import time
import wave

import numpy as np

RATE = 48000
PERIOD = 1 << 17  # Samples in one repeat (2.7 s). Delays up to half of this can be measured.
LOW, HIGH = 200, 10000  # Hz; most speakers and microphones handle this range.
GUARD = RATE * 3 // 2000  # 1.5 ms: closer arrivals of the same sound cannot be told apart.
MIN_OVER_NOISE = 8  # Times the median level; noise alone reaches about 4 to 5.
MIN_SECOND = 0.5  # Level of the second arrival relative to the first; most echoes are weaker.


def test_sound(left_right):
    """Return one period of the test sound, one row per distinct signal.

    The noise repeats without a gap, so any stretch of PERIOD samples holds all of it, and the
    recording does not have to start at the same moment as the playback.
    """
    freq = np.fft.rfftfreq(PERIOD, 1 / RATE)
    level = np.where((freq >= LOW) & (freq <= HIGH), 1 / np.sqrt(np.maximum(freq, 1)), 0)
    phase = np.random.default_rng(20).uniform(0, 2 * np.pi, (2 if left_right else 1, len(freq)))
    sound = np.fft.irfft(level * np.exp(1j * phase), PERIOD)
    return 0.7 * sound / np.abs(sound).max()


def arrivals(recording, sound):
    """Return the level of `sound` in the recording at each arrival time (circular)."""
    freq = np.fft.rfftfreq(PERIOD, 1 / RATE)
    reference = np.fft.rfft(sound)
    band = (freq > LOW) & (freq < HIGH)
    response = np.zeros(len(freq), complex)
    response[band] = np.fft.rfft(recording)[band] / reference[band]
    response[band] *= np.sin(np.pi * (freq[band] - LOW) / (HIGH - LOW)) ** 2
    # Keeping only positive frequencies makes the magnitude a smooth envelope.
    return np.abs(np.fft.ifft(response, PERIOD))


def peak_time(level, index):
    """Refine a peak to below one sample with a parabola."""
    left, mid, right = level[index - 1], level[index], level[(index + 1) % PERIOD]
    curve = left - 2 * mid + right
    return index + (0.5 * (left - right) / curve if curve else 0)


def heard(level, index):
    return level[index] > MIN_OVER_NOISE * np.median(level) > 0


def same_paths(levels, peaks):
    """Tell if the weaker arrivals of both signals match too, as they do from the same speakers."""
    rest = []
    for level in levels:
        level = np.maximum(level - 5 * np.median(level), 0)  # Leave out the noise.
        for peak in peaks:
            level[np.arange(peak - GUARD, peak + GUARD + 1) % PERIOD] = 0
        rest.append(level)
    a, b = rest
    return a @ b > 0.6 * np.sqrt((a @ a) * (b @ b))


def measure(recording, sounds):
    """Return (delay in ms or None, text) for the last PERIOD samples of a recording."""
    recording = recording[-PERIOD:]
    levels = [arrivals(recording, sound) for sound in sounds]
    peaks = [int(level.argmax()) for level in levels]

    if len(sounds) == 2:
        missing = [n for n, l, p in zip(("left", "right"), levels, peaks) if not heard(l, p)]
        if missing:
            return None, f"Cannot hear the test sound from: {', '.join(missing)}"
        first, second = (peak_time(l, p) for l, p in zip(levels, peaks))
        names = "Right", "left"
    else:
        level, peak = levels[0], peaks[0]
        if not heard(level, peak):
            return None, "Cannot hear the test sound"
        others = level.copy()
        others[np.arange(peak - GUARD, peak + GUARD + 1) % PERIOD] = 0
        # Only true peaks count, not the slope of the first arrival at the edge of the guard.
        others[(level < np.roll(level, 1)) | (level < np.roll(level, -1))] = 0
        other = int(others.argmax())
        if not heard(level, other) or others[other] < MIN_SECOND * level[peak]:
            return None, "Only one arrival: in sync (below 1.5 ms), or one speaker is too quiet"
        first, second = peak_time(level, peak), peak_time(level, other)
        names = "Quieter speaker", "louder one"

    delay = ((second - first + PERIOD / 2) % PERIOD - PERIOD / 2) / RATE * 1000
    order = "after" if delay >= 0 else "before"
    text = f"{names[0]} arrives {abs(delay):7.2f} ms {order} the {names[1]}"
    if len(sounds) == 2 and abs(delay) < 0.1 and same_paths(levels, peaks):
        text += " (not valid if both speakers play both channels: then omit --left-right)"
    return delay, text


def listen(sounds, play, input_device, output_device):
    try:
        import sounddevice as sd
    except (ImportError, OSError) as error:
        raise ValueError(f"cannot load sounddevice ({error}); try: pip install sounddevice")

    recording = np.zeros(PERIOD, np.float32)
    received = 0
    position = 0
    lock = threading.Lock()
    output = np.stack((sounds[0], sounds[-1]), axis=1).astype(np.float32)

    def on_input(data, frames, _time, _status):
        nonlocal recording, received
        with lock:
            recording = np.concatenate((recording, data[:, 0]))[-PERIOD:]
            received += frames

    def on_output(data, frames, _time, _status):
        nonlocal position
        data[:] = output[np.arange(position, position + frames) % PERIOD]
        position = (position + frames) % PERIOD

    streams = [sd.InputStream(RATE, channels=1, device=input_device, callback=on_input)]
    try:
        if play:
            streams.append(sd.OutputStream(RATE, channels=2, device=output_device, callback=on_output))
        for stream in streams:
            stream.start()
        print("Listening. Press Ctrl+C to stop.", flush=True)
        while True:
            time.sleep(1)
            with lock:
                snapshot, ready = recording, received >= PERIOD
            if ready:
                print(measure(snapshot, sounds)[1], flush=True)
    finally:
        for stream in streams:
            stream.close()


def main():
    parser = argparse.ArgumentParser(
        description="Measure the delay between two speakers with one microphone.",
        epilog="Sound takes about 2.9 ms per meter, so put the microphone at the listening "
        "position, or equally far from both speakers to measure only the electronic delay.",
    )
    parser.add_argument("--left-right", action="store_true", help="the speakers play the left and right channel")
    parser.add_argument("--no-play", action="store_true", help="only listen; something else plays the test sound")
    parser.add_argument("--save", metavar="WAV", help="write the test sound to a file and exit")
    parser.add_argument("--file", help="analyze a recording instead of listening")
    parser.add_argument("--devices", action="store_true", help="list the audio devices and exit")
    parser.add_argument("--input", help="microphone: number or part of the name")
    parser.add_argument("--output", help="playback device: number or part of the name")
    args = parser.parse_args()

    def device(value):
        return int(value) if value and value.isdigit() else value

    sounds = test_sound(args.left_right)
    try:
        if args.save:
            stereo = np.stack((sounds[0], sounds[-1]), axis=1)
            with wave.open(args.save, "wb") as file:
                file.setnchannels(2)
                file.setsampwidth(2)
                file.setframerate(RATE)
                # About a minute, so that a player that pauses between repeats matters less.
                file.writeframes(np.tile((stereo * 32767).astype("<i2"), (22, 1)).tobytes())
            print(f"Wrote {args.save}. Play it on repeat.")
        elif args.file:
            from audio_offset import decode

            audio = decode(args.file, 1, rate=RATE)[0]
            if len(audio) < PERIOD:
                raise ValueError(f"the recording must be at least {PERIOD / RATE:.1f} s long")
            for end in range(PERIOD, len(audio) + 1, RATE):
                print(f"{end / RATE:6.1f} s  {measure(audio[:end], sounds)[1]}")
        elif args.devices:
            import sounddevice

            print(sounddevice.query_devices())
        else:
            listen(sounds, not args.no_play, device(args.input), device(args.output))
    except KeyboardInterrupt:
        print()
    except Exception as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
