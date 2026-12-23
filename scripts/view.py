# SPDX-License-Identifier: MIT OR Apache-2.0
"""Make a "seen from reading distance" preview of a simulated panel image.

Averages each 4x4 block in linear light, as eyes and paper do. Image viewers shrink dithered
images in gamma-encoded sRGB or by skipping pixels, which shows wrong colors for dither patterns.
Writes <name>-view.png next to each input. Needs Pillow and numpy.
    python3 scripts/view.py target/sim/palette6-light.png ...
"""

import sys

import numpy as np
from PIL import Image


def main() -> None:
    for path in sys.argv[1:]:
        a = np.asarray(Image.open(path).convert("RGB")).astype(float) / 255
        lin = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
        h, w, _ = lin.shape
        lin = lin[: h // 4 * 4, : w // 4 * 4].reshape(h // 4, 4, w // 4, 4, 3).mean((1, 3))
        enc = np.where(lin <= 0.0031308, 12.92 * lin, 1.055 * lin ** (1 / 2.4) - 0.055)
        out = path.removesuffix(".png") + "-view.png"
        Image.fromarray((enc * 255 + 0.5).clip(0, 255).astype("uint8")).save(out)
        print(out)


if __name__ == "__main__":
    main()
