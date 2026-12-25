"""The soundtrack: 21 s, 120 BPM, D minor to F major, written for the cuts in video.html. Writes audio.wav."""
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, fftconvolve, sosfilt
SR, LENGTH, BEAT = 48000, 21.0, 0.5
N = int(SR * LENGTH); rng = np.random.default_rng(5)
CUTS = (3, 7, 11, 15, 18)
time = lambda d: np.arange(int(SR * d)) / SR
hz = lambda note: 440 * 2 ** ((note - 69) / 12)
bus = {name: np.zeros((N, 2)) for name in ("drums", "bass", "pad", "keys", "fx")}
def low(x, f, order=2): return sosfilt(butter(order, f / (SR / 2), output="sos"), x)
def high(x, f, order=2): return sosfilt(butter(order, f / (SR / 2), "high", output="sos"), x)
def add(name, sound, at, gain=1.0, pan=0.0):
    i = int(round(at * SR)); sound = sound[: max(0, N - i)]
    bus[name][i : i + len(sound), 0] += gain * np.cos((pan + 1) * np.pi / 4) * sound
    bus[name][i : i + len(sound), 1] += gain * np.sin((pan + 1) * np.pi / 4) * sound
def kick():
    t = time(.32); return np.sin(2 * np.pi * np.cumsum(46 + 70 * np.exp(-t * 34)) / SR) * np.exp(-t * 10) * np.minimum(1, (.32 - t) / .02)
def brush(d=.05, f=6500): t = time(d); return high(rng.standard_normal(len(t)), f) * np.exp(-t * 90)
def clap(): t = time(.16); return low(high(rng.standard_normal(len(t)), 900), 5200) * np.exp(-t * 28)
def mallet(note, d=.9, bright=.35):
    t = time(d); f = hz(note)
    return (np.sin(2 * np.pi * f * t) + bright * np.sin(2 * np.pi * 3.0 * f * t) * np.exp(-t * 16) + .12 * np.sin(2 * np.pi * 2 * f * t)) * np.exp(-t * 5.5) * np.minimum(1, t / .003) * np.minimum(1, (d - t) / .05)
def chord(notes, d):
    t = time(d); s = sum(2 * ((hz(n) * 2 ** (c / 1200) * t + rng.random()) % 1) - 1 for n in notes for c in (-7, 0, 7))
    return low(s, 900) / (3 * len(notes)) * np.minimum(1, t / .25) * np.minimum(1, (d - t) / .3)
def bass(note, d):
    t = time(d); f = hz(note); return low(np.sin(2 * np.pi * f * t) + .3 * np.sin(4 * np.pi * f * t), 420) * np.minimum(1, t / .008) * np.minimum(1, (d - t) / .04) * np.exp(-t * 1.2)
# (start, end, bass, chord): each cut lands on a new chord.
CHORDS = [(0, 3, 38, (62, 65, 69)), (3, 5, 34, (58, 62, 65)), (5, 7, 41, (57, 60, 65)), (7, 9, 38, (57, 62, 65)), (9, 11, 34, (58, 62, 65)),
          (11, 12.5, 43, (58, 62, 67)), (12.5, 15, 41, (57, 60, 65)), (15, 16.5, 34, (58, 62, 65)), (16.5, 18, 36, (55, 60, 64)), (18, 21, 41, (57, 60, 65, 72))]
for start, end, root, notes in CHORDS:
    add("pad", chord(notes, end - start + .25), start, .5 if start else .3)
    if start >= 3:
        for k in range(int(round((end - start) / BEAT))):
            if start < 18 or k == 0: add("bass", bass(root, BEAT * .95 if start < 18 else 2.4), start + k * BEAT, .34)
    if 3 <= start < 18:
        line = [notes[0] + 12, notes[1] + 12, notes[2] + 12, notes[1] + 12]
        for k in range(int(round((end - start) / (BEAT / 2)))): add("keys", mallet(line[k % 4], .5, .2), start + k * BEAT / 2, .10 if k % 2 else .14, -.35 if k % 2 else .35)
for k in range(12): add("keys", mallet(62 if k % 4 else 50, .25, .1), k * BEAT / 2, .10, (-1) ** k * .3)  # four agents ticking along
for k in range(int(LENGTH / BEAT)):
    at = k * BEAT
    if 3 <= at < 18 and not 14.5 <= at < 15:
        add("drums", kick(), at, .62); add("drums", brush(), at + BEAT / 2, .09, .25)
        if at >= 7: add("drums", brush(.03, 8000), at + BEAT / 4, .035, -.3); add("drums", brush(.03, 8000), at + 3 * BEAT / 4, .045, -.1)
        if at >= 7 and int(round((at - 7) / BEAT)) % 2: add("drums", clap(), at, .13)
# The "needs you" motif: the amber dot in the hook, in the logo and in the app sound the same.
for at, gain in ((1.5, .30), (3.75, .30), (11.5, .24)):
    add("fx", mallet(81, 1.4, .25), at, gain, -.1); add("fx", mallet(86, 1.4, .25), at + BEAT / 4, gain * .8, .15)
def swell(d=.5): t = time(d); return low(high(rng.standard_normal(len(t)), 400), 2600) * (t / d) ** 2.5 * np.minimum(1, (d - t) / .02)
for at in CUTS: add("fx", swell(), at - .5, .07)
def tap(): t = time(.035); return low(high(rng.standard_normal(len(t)), 1200), 4200) * np.exp(-t * 130)
for at in (*np.linspace(8.47, 9.56, 16), 12.32, 12.38, 12.44, 13.5, 13.87): add("fx", tap(), at, .07 if at < 12 else .15)
for note, k in ((65, 0), (72, 1), (77, 2), (81, 3)): add("keys", mallet(note, 2.4, .2), 18 + k * BEAT / 4, .2, (k - 1.5) * .2)
t = time(1.6); room = np.stack([low(rng.standard_normal(len(t)), 5000) * np.exp(-t * 4.2) for _ in range(2)], 1); room /= np.sqrt((room ** 2).sum(0))
duck = np.ones(N)
for k in range(6, 36):
    i = int(k * BEAT * SR); n = int(.22 * SR); duck[i : i + n] = np.minimum(duck[i : i + n], .55 + .45 * np.linspace(0, 1, n))
wet = sum(bus[name] * g for name, g in (("keys", .5), ("fx", .6), ("pad", .25)))
wet = np.stack([fftconvolve(wet[:, c], room[:, c])[:N] for c in (0, 1)], 1)
mix = bus["drums"] + (bus["bass"] + bus["pad"]) * duck[:, None] + bus["keys"] + bus["fx"] + .30 * wet
mix = np.stack([high(mix[:, c], 30) for c in (0, 1)], 1)
fade = np.minimum(1, np.minimum(np.arange(N) / (.02 * SR), (N - np.arange(N)) / (1.4 * SR)))[:, None]
mix = np.tanh(mix / np.abs(mix).max() * 1.5) * fade
wavfile.write("audio.wav", SR, (mix / np.abs(mix).max() * .62 * 32767).astype(np.int16))
