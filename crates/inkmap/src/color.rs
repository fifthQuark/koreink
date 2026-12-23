// SPDX-License-Identifier: MIT OR Apache-2.0
//! sRGB, linear light and OKLab (docs/02 "Pipeline").

/// A color as three numbers, usually linear sRGB.
pub type Rgb = [f64; 3];

const M1: [[f64; 3]; 3] = [
    [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
    [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
    [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
];
const M2: [[f64; 3]; 3] = [
    [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
    [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
    [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
];

/// Matrix times vector.
pub fn mul(m: &[[f64; 3]; 3], v: Rgb) -> Rgb {
    let [a, b, c] = m;
    let dot = |row: &[f64; 3]| row[0] * v[0] + row[1] * v[1] + row[2] * v[2];
    [dot(a), dot(b), dot(c)]
}

/// Inverse of a 3x3 matrix, or `None` if it is (nearly) singular.
pub fn invert(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }
    let s = 1.0 / det;
    Some([
        [
            (e * i - f * h) * s,
            (c * h - b * i) * s,
            (b * f - c * e) * s,
        ],
        [
            (f * g - d * i) * s,
            (a * i - c * g) * s,
            (c * d - a * f) * s,
        ],
        [
            (d * h - e * g) * s,
            (b * g - a * h) * s,
            (a * e - b * d) * s,
        ],
    ])
}

/// sRGB encoded value 0..1 to linear light.
pub fn decode(c: f64) -> f64 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light 0..1 to sRGB encoded.
pub fn encode(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// An 8-bit sRGB pixel to linear light.
pub fn linear(rgb8: [u8; 3]) -> Rgb {
    rgb8.map(|c| decode(f64::from(c) / 255.0))
}

/// Linear light to OKLab.
pub fn oklab(rgb: Rgb) -> Rgb {
    let lms = mul(&M1, rgb).map(f64::cbrt);
    mul(&M2, lms)
}

/// OKLab to linear light.
pub fn from_oklab(lab: Rgb) -> Rgb {
    // Inverses computed once: the matrices are fixed and invertible.
    use std::sync::OnceLock;
    type Matrix = [[f64; 3]; 3];
    static INV: OnceLock<(Matrix, Matrix)> = OnceLock::new();
    let (i1, i2) = INV.get_or_init(|| {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        (
            invert(&M1).unwrap_or(identity),
            invert(&M2).unwrap_or(identity),
        )
    });
    let lms = mul(i2, lab).map(|v| v * v * v);
    mul(i1, lms)
}

/// Relative luminance of linear sRGB.
pub fn luminance(rgb: Rgb) -> f64 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// OKLab chroma.
pub fn chroma(lab: Rgb) -> f64 {
    lab[1].hypot(lab[2])
}

/// Scale OKLab lightness so that source black lands on the panel's black (docs/02 step 1).
pub fn scale_lightness(lab: Rgb, black_l: f64) -> Rgb {
    [black_l + (1.0 - black_l) * lab[0], lab[1], lab[2]]
}

/// Linear sRGB to an XRGB8888 pixel, sRGB encoded.
pub fn to_xrgb(rgb: Rgb) -> u32 {
    let b = rgb.map(|c| (encode(c) * 255.0).round() as u32);
    (b[0] << 16) | (b[1] << 8) | b[2]
}

/// The red, green and blue bytes of an XRGB8888 pixel.
pub fn bytes(px: u32) -> [u8; 3] {
    [(px >> 16) as u8, (px >> 8) as u8, px as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_round_trip() {
        for rgb in [
            [1.0, 1.0, 1.0],
            [0.2, 0.5, 0.9],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ] {
            let back = from_oklab(oklab(rgb));
            for (a, b) in rgb.iter().zip(back) {
                assert!((a - b).abs() < 1e-9, "{rgb:?} -> {back:?}");
            }
        }
    }

    #[test]
    fn neutral_lightness_is_cube_root_of_luminance() {
        let lab = oklab([0.25, 0.25, 0.25]);
        assert!((lab[0] - 0.25f64.cbrt()).abs() < 1e-6);
        assert!(chroma(lab) < 1e-6);
    }

    #[test]
    fn srgb_round_trip() {
        for i in 0..=255u8 {
            let c = f64::from(i) / 255.0;
            assert!((encode(decode(c)) - c).abs() < 1e-9);
        }
    }
}
