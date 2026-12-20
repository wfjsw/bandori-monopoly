#!/usr/bin/env python3
"""Synthesize short original UI cues for the board game.

Pure additive synthesis with a soft harmonic series, band-limited noise and
pitch gestures. No samples, recordings or third-party loops are used. The
generated WAV files are source masters; encode with encode.sh for previews.
"""
from pathlib import Path
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, sosfilt

SR = 44100
OUT = Path(__file__).parent


def env(n, attack, decay, power=2.0):
    t = np.arange(n) / SR
    a = np.clip(t / max(attack, 1 / SR), 0, 1)
    d = np.exp(-np.maximum(t - attack, 0) / max(decay, 1e-3))
    return (a ** 1.5) * (d ** power)


def tone(n, freq, attack=0.004, decay=0.22, harmonics=(1, .22, .10, .035), detune=0.015, pan=0.0, vib=0.0):
    t = np.arange(n) / SR
    phase = 2 * np.pi * freq * (1 + vib * np.sin(2 * np.pi * 5.1 * t)) * t
    sig = sum(a * np.sin(phase * h + h * 0.35) for h, a in enumerate(harmonics, 1))
    left, right = np.sqrt((1 - pan) / 2), np.sqrt((1 + pan) / 2)
    return np.stack([sig * left, sig * right], axis=1) * env(n, attack, decay)[:, None]


def filtered_noise(n, cutoff, seed):
    rng = np.random.default_rng(seed)
    sos = butter(2, cutoff, btype='low', fs=SR, output='sos')
    x = sosfilt(sos, rng.normal(0, 1, n))
    return x * env(n, 0.002, 0.018, 1.6)


def save(name, data, peak=0.72):
    data = np.asarray(data, dtype=np.float64)
    data = data / max(1e-9, np.max(np.abs(data))) * peak
    fi = np.iinfo(np.int16)
    wavfile.write(OUT / f'{name}.wav', SR, (data * fi.max * 0.98).astype(np.int16))


def tap():
    n = int(SR * 0.105)
    a = tone(n, 1120, decay=0.032, harmonics=(1, .16, .08), detune=.004)
    b = tone(n, 1680, decay=0.018, harmonics=(1, .08), pan=-.15)
    out = a + 0.32 * b
    out[:400] += filtered_noise(400, 5200, 11)[:, None] * 0.12
    save('tap', out, .52)


def prompt():
    n = int(SR * 0.46)
    out = np.zeros((n, 2))
    for j, (f, gain, pan, start) in enumerate([(659.25, .66, -.12, 0), (987.77, .50, .12, .095)]):
        k = int(start * SR)
        piece = tone(n - k, f, attack=.009, decay=.19, harmonics=(1, .20, .07), pan=pan)
        blend = 1 / (1 + np.exp((np.arange(n - k) / SR - .10) / .018))
        out[k:] += gain * piece * blend[:, None]
    save('prompt', out, .62)


def event():
    n = int(SR * 0.85)
    out = np.zeros((n, 2))
    for f, gain, pan, start, dec in [(523.25, .55, .0, 0, .28), (659.25, .5, -.18, .065, .26), (783.99, .45, .18, .13, .25), (1046.5, .40, .0, .205, .34)]:
        k = int(start * SR)
        out[k:] += gain * tone(n - k, f, attack=.01, decay=dec, harmonics=(1, .18, .05), pan=pan)
    # a quiet shimmer after the last note, not a melody quote
    k = int(.52 * SR)
    sh = tone(n - k, 2093.0, attack=.03, decay=.16, harmonics=(1,), pan=.2) * .085
    out[k:] += sh
    save('event', out, .60)


if __name__ == '__main__':
    tap(); prompt(); event()
    for name, dur in [('tap', .105), ('prompt', .46), ('event', .85)]:
        print(f'{name}.wav: {dur:.2f}s, 44.1 kHz stereo, peak-normalized')
