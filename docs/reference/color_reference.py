#!/usr/bin/env python3
"""Slow, readable reference for docs/02-color-mapping.md. Needs numpy.

It is a test oracle, not product code: inkmap must agree with it.
Panel numbers are PLACEHOLDERS, not measurements of a real display.
Usage: color_reference.py   (prints the test vectors and self-checks)
"""
import numpy as np

# All panel colors: linear sRGB, relative to the panel's own paper white.
CFA = dict(K=[.08, .08, .08], R=[.50, .20, .19], G=[.25, .49, .22], B=[.17, .23, .51])
CFA["W"] = (np.sum([CFA[c] for c in "RGB"], 0) - 2 * np.array(CFA["K"])).tolist()
PALETTE = dict(black=[.05, .05, .05], white=[1, 1, 1], yellow=[.80, .66, .06],
               red=[.36, .04, .03], blue=[.05, .13, .38], green=[.10, .27, .12])
MONO_K = .07
NEUTRAL_C = .02                                   # OKLab chroma below this counts as gray
BAYER2 = np.array([[0, 2], [3, 1]])
BAYER4 = np.block([[4 * BAYER2 + BAYER2[r, c] for c in (0, 1)] for r in (0, 1)])
THRESH = (BAYER4 + .5) / 16                       # position-stable thresholds

M1 = np.array([[.4122214708, .5363325363, .0514459929], [.2119034982, .6806995451, .1073969566],
               [.0883024619, .2817188376, .6299787005]])
M2 = np.array([[.2104542553, .7936177850, -.0040720468], [1.9779984951, -2.4285922050, .4505937099],
               [.0259040371, .7827717662, -.8086757660]])
def decode(c): c = np.asarray(c, float); return np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
def oklab(rgb): return M2 @ np.cbrt(M1 @ np.asarray(rgb, float))
def unoklab(lab): return np.linalg.inv(M1) @ (np.linalg.inv(M2) @ np.asarray(lab, float)) ** 3
def hexrgb(h): return decode([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)])

def fit(lab, inside, kL=1.0, kC=0.35):
    """Constant hue. Pick the in-gamut (L, C) with the least weighted distance."""
    L0, C0 = lab[0], np.hypot(lab[1], lab[2])
    if C0 < 1e-4: return np.array([L0, 0, 0])
    u = lab[1:] / C0
    best = None
    for L in np.linspace(0, 1, 401):
        if not inside(unoklab([L, 0, 0])): continue
        lo, hi = 0., C0
        if inside(unoklab([L, *(u * C0)])): lo = C0
        else:
            for _ in range(24):
                m = (lo + hi) / 2
                lo, hi = (m, hi) if inside(unoklab([L, *(u * m)])) else (lo, m)
        e = kL * (L - L0) ** 2 + kC * (lo - C0) ** 2
        if best is None or e < best[0]: best = (e, L, lo)
    return np.array([best[1], *(u * best[2])])

def scale_L(lab, k_rgb):                          # source black -> panel black
    Lk = oklab(k_rgb)[0]
    return np.array([Lk + (1 - Lk) * lab[0], lab[1], lab[2]])

# --- filtered color (CFA): three drive values in 0..1 ------------------------
K = np.array(CFA["K"]); P = np.stack([np.array(CFA[c]) / CFA["W"] for c in "RGB"], 1)
K = K / CFA["W"]; A = P - K[:, None]; Ainv = np.linalg.inv(A)
def cfa_drive(h):
    ok = lambda c: np.all((d := Ainv @ (c - K)) > -1e-6) and np.all(d < 1 + 1e-6)
    return np.clip(Ainv @ (unoklab(fit(scale_L(oklab(hexrgb(h)), K), ok)) - K), 0, 1)

# --- grayscale: one reflectance, dithered between the two nearest levels -----
def mono_target(h):
    y = hexrgb(h) @ [.2126, .7152, .0722]; Lk = np.cbrt(MONO_K)
    return (Lk + (1 - Lk) * np.cbrt(y)) ** 3
def mono_levels(n): return (np.cbrt(MONO_K) + (1 - np.cbrt(MONO_K)) * np.linspace(0, 1, n)) ** 3
def mono_tile(y, levels):
    i = min(np.searchsorted(levels, y, "right") - 1, len(levels) - 2)
    p = (y - levels[i]) / (levels[i + 1] - levels[i])
    return i + (p > THRESH)

# --- fixed palette: 16 candidates per color, picked by position --------------
def in_hull(c, pts):
    from itertools import combinations
    for t in combinations(range(len(pts)), 4):
        m = np.vstack([pts[list(t)].T, np.ones(4)])
        if abs(np.linalg.det(m)) > 1e-9 and np.all(np.linalg.solve(m, [*c, 1]) > -1e-6): return True
    return False
def palette_pattern(h, n=16):
    names, pts = list(PALETTE), np.array(list(PALETTE.values()), float)
    src = oklab(hexrgb(h))
    neutral = np.hypot(src[1], src[2]) < NEUTRAL_C      # grays use black and white ink only
    tgt = unoklab(fit(scale_L(src, PALETTE["black"]), lambda c: in_hull(c, pts)))
    allowed = [k for k in range(len(pts)) if not neutral or names[k] in ("black", "white")]
    total, picks = np.zeros(3), []
    for i in range(n):
        want = tgt * (i + 1) - total
        j = min(allowed, key=lambda k: np.sum((pts[k] - want) ** 2)); picks.append(j); total += pts[j]
    picks.sort(key=lambda j: (pts[j] @ [.2126, .7152, .0722], j))
    return tgt, total / n, {names[j]: picks.count(j) for j in dict.fromkeys(picks)}

if __name__ == "__main__":
    colors = dict(white="#ffffff", black="#000000", gray="#808080", red="#ff0000", green="#00ff00",
                  blue="#0000ff", yellow="#ffff00", cyan="#00ffff", magenta="#ff00ff",
                  skin="#e0ac69", navy="#1f3a5f")
    print("color    source   mono16 target | cfa drive r,g,b      | 6-ink pattern of 16")
    for n, h in colors.items():
        y = mono_target(h); d = cfa_drive(h); t, m, c = palette_pattern(h)
        print(f"{n:8} {h}  {y:.4f}        | {d[0]:.3f} {d[1]:.3f} {d[2]:.3f}    | {c} err={np.abs(t-m).max():.3f}")
    for n in (2, 4, 16):                          # dithering must keep average reflectance
        lv = mono_levels(n); ys = np.linspace(lv[0], lv[-1], 200)
        e = max(abs(lv[mono_tile(y, lv)].mean() - y) for y in ys)
        print(f"mono {n:2} levels: worst mean error {e:.4f}, allowed {max(np.diff(lv))/32:.4f}")
        assert e <= max(np.diff(lv)) / 32 + 1e-9
    for i in range(0, 256, 5):                    # neutrals must stay neutral
        d = cfa_drive("#%02x%02x%02x" % (i, i, i)); assert np.ptp(d) < 1e-3, (i, d)
    assert np.allclose(cfa_drive("#ffffff"), 1, atol=1e-3) and np.allclose(cfa_drive("#000000"), 0, atol=1e-3)
    print("self-checks passed")
