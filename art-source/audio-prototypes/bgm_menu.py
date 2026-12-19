#!/usr/bin/env python3
"""Original seamless menu loop: warm keys, soft bass and brushed percussion.

Pure additive/noise synthesis; no samples or quoted melodies. The buffer is
exactly one 24-bar loop and every note tail is wrapped around the end, so the
loop point is sample-continuous.
"""
from pathlib import Path
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, sosfilt

SR = 44100
BPM = 96.0
BEAT = 60.0 / BPM
BARS = 24
N = round(BARS * 4 * BEAT * SR)
OUT = Path(__file__).parent
rng = np.random.default_rng(20261219)


def add(buf, start, sig, gain=1.0):
    n = len(sig)
    idx = (start + np.arange(n)) % N
    buf[idx] += sig * gain


def note(freq, dur, attack, decay, harmonics=(1, .28, .12, .05), vib=0.0):
    n = int(dur * SR)
    t = np.arange(n) / SR
    phase = 2 * np.pi * freq * (1 + vib * np.sin(2 * np.pi * 4.6 * t)) * t
    w = sum(a * np.sin(phase * h + h * 0.27) for h, a in enumerate(harmonics, 1))
    e = np.minimum(t / max(attack, 1e-3), 1.0) ** 1.6 * np.exp(-np.maximum(t - attack, 0) / max(decay, .01))
    # fade the tail exactly to zero even when the note wraps
    tail = min(n, int(.03 * SR))
    e[-tail:] *= np.linspace(1, 0, tail)
    return w * e


def pan(sig, p):
    return np.stack([sig * np.sqrt((1 - p) / 2), sig * np.sqrt((1 + p) / 2)], axis=1)


def hz(midi):
    return 440.0 * 2 ** ((midi - 69) / 12)


# D major: Dmaj9 | Bm7 | Gmaj7 | A7sus4 -> A7, each two bars
CHORDS = [
    ([50, 57, 61, 64, 66], 38),
    ([47, 54, 57, 62, 66], 35),
    ([43, 50, 55, 59, 62], 31),
    ([45, 52, 57, 59, 64], 33),
]
BASS = CHORDS
MELODY = [
    (69, 0), (71, .5), (74, 1.25), (76, 2), (74, 2.75), (71, 3.5),
    (69, 4), (66, 4.75), (69, 5.5), (71, 6.5), (74, 7.25),
    (76, 8), (79, 8.5), (76, 9.25), (74, 10), (71, 10.75), (69, 11.5),
    (66, 12), (69, 12.75), (71, 13.5), (74, 14.5), (71, 15.25),
]

pad = np.zeros((N, 2))
arp = np.zeros((N, 2))
bass = np.zeros((N, 2))
mel = np.zeros((N, 2))
drums = np.zeros((N, 2))

for bar in range(BARS):
    ci = (bar // 2) % 4
    tones, root = CHORDS[ci]
    t0 = bar * 4 * BEAT
    # warm pad, two-bar voiced chord with slow swell
    if bar % 2 == 0:
        for k, m in enumerate(tones):
            sig = note(hz(m), 2 * 4 * BEAT + .4, .55, 5.5, harmonics=(1, .22, .09, .03), vib=.0025)
            p = (-.32, .24, -.12, .36, 0)[k % 5]
            add(pad, int(t0 * SR), pan(sig, p), .045 / (1 + .15 * k))
    # bass: root on beat 1, fifth on beat 3
    for b, semi in ((0, 0), (2, 7)):
        sig = note(hz(root + semi), 1.5 * BEAT, .012, .55, harmonics=(1, .35, .12), vib=0)
        add(bass, int((t0 + b * BEAT) * SR), pan(sig, 0), .34)
    # gentle 8th-note plucks through chord tones, with rests
    seq = [0, 2, 4, 2, 3, 1, 4, 2]
    for s in range(8):
        if s in (3, 7) and bar % 2:
            continue
        m = tones[seq[s]] + 12
        sig = note(hz(m), .75 * BEAT, .006, .16, harmonics=(1, .18, .07, .02), vib=.001)
        add(arp, int((t0 + s * .5 * BEAT) * SR), pan(sig, .22 if s % 2 else -.2), .085)
    # sparse kick and brushed off-beat noise
    kt = int(.32 * SR)
    tt = np.arange(kt) / SR
    kick = np.sin(2 * np.pi * (58 + 22 * np.exp(-tt * 26)) * tt) * np.exp(-tt * 16)
    for b in (0, 2):
        add(drums, int((t0 + b * BEAT) * SR), np.stack([kick, kick], axis=1), .24)
    for b in (1, 3):
        hn = int(.11 * SR)
        h = rng.normal(0, 1, hn)
        sos = butter(2, 6800, btype='high', fs=SR, output='sos')
        h = sosfilt(sos, h) * np.hanning(hn)
        add(drums, int((t0 + b * BEAT) * SR), np.stack([h * .8, h], axis=1), .055)

# sparse melody in 4-bar phrases, quiet bell
for phrase in range(BARS // 4):
    base = phrase * 4 * BEAT * 4
    for j, (m, b) in enumerate(MELODY):
        if phrase == 2 and j % 5 == 4:
            continue
        t = base + b * BEAT
        sig = note(hz(m), 1.9 * BEAT, .008, .45, harmonics=(1, .20, .08, .025), vib=.003)
        add(mel, int(t * SR), pan(sig, .16 if j % 2 else -.14), .105)

mix = pad + arp + bass + mel + drums
# tiny circular stereo delay for cohesion; tails wrap with the loop
wet = np.zeros_like(mix)
wet[:, 0] = np.roll(mix[:, 1], int(.28 * SR)) * .16
wet[:, 1] = np.roll(mix[:, 0], int(.41 * SR)) * .13
mix = mix + wet
# remove DC / sub rumble
for ch in range(2):
    sos = butter(2, 32, btype='high', fs=SR, output='sos')
    mix[:, ch] = sosfilt(sos, mix[:, ch])
peak = np.max(np.abs(mix))
mix = mix / peak * .78
wavfile.write(OUT / 'bgm_menu_loop.wav', SR, (mix * 32767).astype(np.int16))
print(f'{N} samples, {N/SR:.3f}s, peak {np.max(np.abs(mix)):.3f}')
