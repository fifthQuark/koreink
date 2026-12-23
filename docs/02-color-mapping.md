# 02 Color mapping (`inkmap`)

## Three kinds of panel

| Kind | Examples | What a pixel can be |
|---|---|---|
| `mono` | Carta | One gray level, usually 16 |
| `cfa` | Kaleido | Gray pixels under a red, green and blue filter pattern |
| `palette` | Gallery, Spectra | One of a few fixed ink colors, chosen per pixel |

E Ink lists Kaleido 3 at 16 grays and 4,096 colors, with 300 ppi in black and white and
150 ppi in color. 4,096 is 16 x 16 x 16: three filtered subpixels with 16 levels each. The
filter also darkens the page and mutes color, so correct mapping is relative to the panel's
own paper, not to an LCD white.

## Pipeline

```
sRGB pixel -> linear light -> OKLab
  -> scale lightness into the panel's black..paper range
  -> fit into the panel's color range at constant hue
  -> panel values -> position-based dither to real levels
```

Everything up to "panel values" depends only on the input color, so it is computed once per
profile into a lookup table. The live path is table lookup plus dither.

### 1. Lightness

All panel measurements are linear sRGB **divided by the panel's paper white**, so paper is
(1,1,1). With `Lk` the OKLab lightness of the panel's black: `L' = Lk + (1 - Lk) * L`.

### 2. Gamut fit

Keep OKLab hue. Among colors the panel can show at that hue, pick the lightness and chroma
that minimize `kL*(L-L0)^2 + kC*(C-C0)^2`, with `kL = 1.0` and `kC = 0.35`.

Do not only reduce chroma at fixed lightness. Bright yellow has almost no available chroma
at its own lightness on these panels, so it would turn into blank paper.

### 3a. `mono`

`Y = 0.2126R + 0.7152G + 0.0722B` in linear light. Scale its lightness as above to get
target reflectance. Dither between the two nearest levels: with
`p = (Y - lower) / (upper - lower)`, show `upper` where `p > threshold(x, y)`. Working in
reflectance keeps the average brightness right for 2, 4 or 16 levels.

### 3b. `cfa`

With K the panel black and R, G, B the measured colors with one filter channel fully on:

    color = K + r*(R - K) + g*(G - K) + b*(B - K)      r, g, b in 0..1

Invert the 3x3 matrix to get `r, g, b`. A color is in range when all three are in 0..1.
Neutral input gives r = g = b, so black text uses every gray pixel and stays full resolution.

Then, by `output` in the profile:

- `rgb`: the driver applies the filter pattern. Write each channel's level into XRGB8888.
- `mosaic`: the driver wants one gray value per physical pixel. Pick the channel whose filter
  covers `(x, y)`, using `pattern` from the profile, and write it to all three bytes. First
  average the *color difference* (channel minus neutral) over one color cell while leaving
  the neutral part alone. This removes color fringes and keeps text edges sharp.

### 3c. `palette`

For each table entry, build a list of 16 inks whose average is the target: 16 times, add the
ink closest to `target*(i+1) - sum_so_far`. Sort the list by luminance, then index it with a
16-value position threshold. (This is the pattern-dither method associated with Knoll and
Yliluoma.)

**Neutral rule:** if source chroma is below 0.02 in OKLab, only black and white ink may be
used. Without this rule, plain gray becomes a mix of blue, yellow and green specks.

### 4. Dither thresholds

Start with the 4x4 Bayer matrix, thresholds `(m + 0.5) / 16`, indexed by panel `x` and `y`.
A 64x64 blue-noise tile is a later option with a less visible grid. On `cfa` with `mosaic`,
index by color-cell position so that the pattern does not beat against the filter pattern.

Set `text_snap`: target reflectances within 2% of the black-to-paper range from black or paper
snap to it, so page backgrounds and text cores contain no stray dots.

### Color off

`set-color off` on a `cfa` panel uses `mono` math with r = g = b. On `palette` it allows only
black and white inks. Switching remaps the whole screen with a full refresh.

### Color modes and picture settings

People choose these in the Screen panel (`docs/10`), for one app or all apps.

| Mode | Effect on step 2 |
|---|---|
| Natural | As specified above |
| Vivid | Multiply source chroma by 1.35 and raise `kC` to 0.8, so color wins over exact lightness |
| Gray | The Color off path |

*Color strength* scales the chroma factor from 0.5 to 1.5. *Contrast* bends lightness around the middle before step 1.
Neutral colors stay neutral in every mode. The numbers are starting points to tune by eye on a real panel. Each
combination is its own lookup table, so apply slider changes on release and keep the last few tables cached.

## Profile format

```ini
[panel]
name = Example filtered color panel
kind = cfa                 ; mono | cfa | palette
measured = false           ; true only for colorimeter data
output = rgb               ; cfa only: rgb | mosaic
levels = 16
dither = de                ; de | driver | none (D40: driver = gamut fit only, 8-bit output; none = nearest level)

[match]
compatible =               ; device-tree string, optional
output =                   ; KMS connector name, optional
driver =                   ; DRM driver name, optional; also picks that card (D46)

[color]                    ; linear sRGB relative to paper white
black   = 0.08 0.08 0.08
red     = 0.50 0.20 0.19
green   = 0.25 0.49 0.22
blue    = 0.17 0.23 0.51
pattern =                  ; mosaic only, rows such as RGB/GBR/BRG
; ink.<name> = r g b       ; palette only, one line per ink
; out.<name> = #rrggbb      ; palette only: value the driver expects for that ink.
;                           ; Default: the ink's plain color, black #000000, white #ffffff, red #ff0000 ...
paper = 0.78 0.77 0.73     ; linear sRGB of paper white against a monitor white, for simulate only.
                           ; Placeholder while measured = false
; reflectance = ...        ; optional measured value per gray level

[refresh]                  ; see docs/03
```

With no `reflectance`, assume levels evenly spaced in OKLab lightness. When the paper-white
patch is not the sum of the parts, scale R, G and B so that r = g = b = 1 gives paper.

The color values above are **placeholders for testing**, not Kaleido measurements. Likewise
`pattern` must come from a datasheet, driver source or a microscope photo.

**Measuring a panel:** show full patches of black, white, red, green, blue and each gray, wait
for the image to settle, then measure with a reflective colorimeter, front light off. Provide
`koreinkctl patches` to step through them. A phone photo is only good for a rough check.

## API

```rust
impl Panel { pub fn parse(text: &str) -> Result<Panel, ProfileError>; }   // error has a line
impl Panel { pub fn cache_key(&self) -> u64; }                       // profile and library version
impl Lut   { pub fn build(panel: &Panel, tone: &Tone) -> Lut;
             pub fn to_bytes(&self) -> Vec<u8>;
             pub fn from_bytes(panel: &Panel, bytes: &[u8]) -> Option<Lut>; }

pub enum ColorMode { Natural, Vivid, Gray }
/// strength and contrast are 0..=100, 50 means no change.
pub struct Tone { pub mode: ColorMode, pub strength: u8, pub contrast: u8 }

/// Fast1Bit: two levels, black and paper, same thresholds and text_snap. On palette, black and white ink.
pub enum Quality { Full, Fast1Bit }
pub struct Frame<'a>    { pub px: &'a [u32],     pub stride: usize, pub w: usize, pub h: usize }
pub struct FrameMut<'a> { pub px: &'a mut [u32], pub stride: usize, pub w: usize, pub h: usize }

/// `area` is in panel coordinates and is clipped to the frame. Errors on a frame whose stride
/// or size does not fit its buffer, or when `src` and `dst` differ in size.
pub fn map(lut: &Lut, q: Quality, src: Frame, dst: FrameMut, area: Rect) -> Result<(), FrameError>;
pub fn expand(panel: &Panel, area: Rect) -> Rect;            // extra pixels for neighbor reads
pub fn simulate(panel: &Panel, mapped: Frame, out: FrameMut);
```

**Output values (D40):** level `i` of `n` is written as `round(i * 255 / (n - 1))` in R, G and B.
On `palette`, each ink is written as its `out.<name>` value.

**Tone (D40):** strength 0..100 maps linearly to a chroma factor of 0.5..1.5, multiplied with
Vivid's 1.35. Contrast 0..100 maps to a slope `k` at middle gray from 0.6 to 1.5 (1.0 at 50). The
curve is the symmetric cubic through 0 and 1 with slope `k` at 0.5 and `3 - 2k` at the ends. D40
said 1.6 at the top; 1.5 is the steepest slope at which the curve never falls (test 6), so the code
uses 1.5 (D41). Both are starting points to tune by eye.

Color table: 33x33x33 for `cfa` with tetrahedral interpolation; 32x32x32 nearest for
`palette`; 4096 luminance bins for `mono` (256 entries left visible steps in dark gradients
after lightness scaling, D41). `inkmap` does no file I/O: `koreink` builds tables off the
main thread and caches them in `~/.cache/koreink` with `to_bytes` and `cache_key`. The reference
script searches slowly on purpose; the Rust builder must be faster.

**Speed target, to be confirmed on hardware:** a full 1872x1404 frame in under 60 ms on one
Cortex-A55 core, and a line of text in under 3 ms. Write plain safe Rust first and check
that the compiler vectorizes it. If explicit NEON is needed, keep it in one small, separately
reviewed module and ask before relaxing the `forbid` on this crate.

## Reference values

Generated by `docs/reference/color_reference.py` with its placeholder panels.

| Color | Source | Mono reflectance | CFA r, g, b | Six-ink pattern of 16 |
|---|---|---|---|---|
| white | #ffffff | 1.0000 | 1.000 1.000 1.000 | white 16 |
| black | #000000 | 0.0700 | 0.000 0.000 0.000 | black 16 |
| gray | #808080 | 0.4473 | 0.431 0.431 0.431 | black 10, white 6 |
| red | #ff0000 | 0.4442 | 1.000 0.206 0.119 | red 8, blue 2, yellow 2, white 4 |
| green | #00ff00 | 0.8249 | 0.327 1.000 0.341 | blue 2, green 2, yellow 2, white 10 |
| blue | #0000ff | 0.2835 | 0.000 0.124 0.999 | blue 13, yellow 1, white 2 |
| yellow | #ffff00 | 0.9571 | 0.838 1.000 0.366 | blue 1, yellow 3, white 12 |
| skin | #e0ac69 | 0.6521 | 1.000 0.643 0.160 | red 4, blue 1, yellow 5, white 6 |
| navy | #1f3a5f | 0.2332 | 0.000 0.142 0.561 | blue 13, green 1, yellow 1, white 1 |

Red (0.4442) and gray (0.4473) are almost identical in mono. That is correct physics and the
reason for the rule that color never carries meaning alone.

## Required tests

1. `cfa` values match the table within 0.02 per channel. `mono` within 0.002.
2. Every gray input gives equal r, g and b, and only black and white ink on `palette`.
3. The average of a dithered tile is within 1/32 of a level step of the target, before
   `text_snap`.
4. **Partial equals full:** mapping any random set of rectangles, each expanded with
   `expand`, gives the same bytes as mapping the full frame.
5. Mapping the same input twice gives the same bytes.
6. A smooth lightness ramp never gets darker as the input gets lighter. Read as (D41): a gray
   ramp strictly; the exact `cfa` color before dithering strictly; a dithered colored tile within
   test 3's bound (1/32 of the largest level step), because each channel is dithered on its own.
   On `palette` the 16-ink pattern method itself can dip up to 0.05 (open question P1 in
   `docs/plans/m0-m1.md`).
7. Malformed profiles return an error with a line number. Fuzz the parser
   with `cargo fuzz`; it must never panic.
