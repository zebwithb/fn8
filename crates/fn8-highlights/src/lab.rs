//! 8-bit Lab colour as OpenCV computes it (`cv2.cvtColor(..., COLOR_BGR2LAB)` on 8-bit BGR):
//! fixed-point integer steps with 2 lookup tables. The prototype of WP-AC1 used it, so the rule
//! needs the same values to give the same boxes. The test `private_lab_is_bit_exact_with_opencv`
//! compares each of the 16,777,216 colours with OpenCV 4.10 (0 differ).
//!
//! The method is the published sRGB to CIE Lab conversion (D65 white point) with the integer
//! scales of OpenCV: 12 bits for XYZ, 3 more bits for the gamma table. The constants, the integer
//! steps and the cube root polynomial follow OpenCV 4.10 (`modules/imgproc/src/color_lab.cpp`,
//! `modules/core/src/softfloat.cpp`, Apache License 2.0).

/// The bits of the XYZ fixed-point values.
const LAB_SHIFT: i32 = 12;
/// The extra bits of the gamma table.
const GAMMA_SHIFT: i32 = 3;
/// The bits of the cube root table values.
const LAB_SHIFT2: i32 = LAB_SHIFT + GAMMA_SHIFT;
/// The size of the cube root table: XYZ values up to 1.5 times white.
const CBRT_SIZE: usize = 256 * 3 / 2 * (1 << GAMMA_SHIFT);

/// sRGB to XYZ (D65), rows X, Y, Z, columns R, G, B. The bits of the OpenCV constants.
const SRGB_TO_XYZ: [u64; 9] = [
    0x3fda65a14488c60d,
    0x3fd6e297396d0918,
    0x3fc71819d2391d58,
    0x3fcb38cda6e75ff6,
    0x3fe6e297396d0918,
    0x3fb279aae6c8f755,
    0x3f93cc4ac6cdaf4b,
    0x3fbe836eb4e98138,
    0x3fee68427418d691,
];
/// The D65 white point X, Y, Z. The bits of the OpenCV constants.
const D65: [u64; 3] = [0x3fee6a22b3892ee8, 0x3ff0000000000000, 0x3ff16b8950763a19];

/// The lookup tables of the conversion.
#[derive(Debug)]
pub(crate) struct Lab {
    /// For each of X, Y, Z and each of the channels B, G, R: the sRGB gamma of each 8-bit value
    /// (times 255 * 8) times the fixed-point coefficient of the channel. A sum of 3 entries is
    /// the fixed-point X, Y or Z of OpenCV.
    terms: Box<[[[i32; 256]; 3]; 3]>,
    /// The Lab function f(t) of each XYZ value, times 2^15.
    cbrt: Box<[u16; CBRT_SIZE]>,
}

impl Lab {
    pub(crate) fn new() -> Self {
        let mut gamma = [0i32; 256];
        for (i, g) in gamma.iter_mut().enumerate() {
            let x = i as f32 / 255.0;
            let linear = apply_gamma(x);
            *g = (255.0f32 * (1 << GAMMA_SHIFT) as f32 * linear).round_ties_even() as i32;
        }
        let threshold = 216.0f32 / 24389.0;
        let scale = 841.0f32 / 108.0;
        let bias = 16.0f32 / 116.0;
        let step = 1.0f32 / (255.0f32 * (1 << GAMMA_SHIFT) as f32);
        let mut cbrt = Box::new([0u16; CBRT_SIZE]);
        for (i, c) in cbrt.iter_mut().enumerate() {
            let x = step * i as f32;
            let f = if x < threshold {
                x.mul_add(scale, bias)
            } else {
                cube_root(x)
            };
            *c = ((1 << LAB_SHIFT2) as f32 * f).round_ties_even() as u16;
        }
        let mut terms = Box::new([[[0i32; 256]; 3]; 3]);
        let one = f64::from(1 << LAB_SHIFT);
        for (row, channels) in terms.iter_mut().enumerate() {
            let white = f64::from_bits(D65[row]);
            let c = |col: usize| {
                (one * f64::from_bits(SRGB_TO_XYZ[row * 3 + col]) / white).round_ties_even() as i32
            };
            // The pixels are BGR: channel 0 is blue (column 2 of the matrix).
            for (channel, coeff) in channels.iter_mut().zip([c(2), c(1), c(0)]) {
                for (term, g) in channel.iter_mut().zip(gamma) {
                    *term = g * coeff;
                }
            }
        }
        Lab { terms, cbrt }
    }

    /// L, a and b (8 bits each, a and b with 128 added) of one BGR pixel.
    #[cfg(test)]
    pub(crate) fn lab(&self, b: u8, g: u8, r: u8) -> (u8, u8, u8) {
        let px = [b, g, r];
        let (fx, fy, fz) = (self.f(&px, 0), self.f(&px, 1), self.f(&px, 2));
        (Self::l(fy), Self::a(fx, fy), Self::b(fy, fz))
    }

    /// f(X), f(Y) or f(Z) (`row` 0, 1 or 2) of a BGR pixel.
    #[inline]
    pub(crate) fn f(&self, px: &[u8; 3], row: usize) -> i32 {
        let t = &self.terms[row];
        let sum = t[0][usize::from(px[0])] + t[1][usize::from(px[1])] + t[2][usize::from(px[2])];
        let index = descale(sum, LAB_SHIFT) as usize;
        i32::from(self.cbrt[index.min(CBRT_SIZE - 1)])
    }

    /// L from f(Y).
    #[inline]
    pub(crate) fn l(fy: i32) -> u8 {
        let l_scale = (116 * 255 + 50) / 100;
        let l_shift = -((16 * 255 * (1 << LAB_SHIFT2) + 50) / 100);
        saturate(descale(l_scale * fy + l_shift, LAB_SHIFT2))
    }

    /// a (with 128 added) from f(X) and f(Y).
    #[inline]
    pub(crate) fn a(fx: i32, fy: i32) -> u8 {
        saturate(descale(
            500 * (fx - fy) + 128 * (1 << LAB_SHIFT2),
            LAB_SHIFT2,
        ))
    }

    /// b (with 128 added) from f(Y) and f(Z).
    #[inline]
    pub(crate) fn b(fy: i32, fz: i32) -> u8 {
        saturate(descale(
            200 * (fy - fz) + 128 * (1 << LAB_SHIFT2),
            LAB_SHIFT2,
        ))
    }
}

/// Divides by 2^n with rounding (`CV_DESCALE`).
#[inline]
fn descale(v: i32, n: i32) -> i32 {
    (v + (1 << (n - 1))) >> n
}

#[inline]
fn saturate(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// The sRGB transfer function (8-bit value / 255 to linear light), as OpenCV computes it: in
/// double precision, rounded to single precision.
fn apply_gamma(x: f32) -> f32 {
    let x = f64::from(x);
    let threshold = 809.0 / 20000.0;
    let low_scale = 323.0 / 25.0;
    let power = 12.0 / 5.0;
    let shift = 11.0 / 200.0;
    let linear = if x <= threshold {
        x / low_scale
    } else {
        ((x + shift) / (1.0 + shift)).powf(power)
    };
    linear as f32
}

/// The cube root of a positive normal number as OpenCV computes it for its tables: a quartic
/// rational polynomial in double precision on the mantissa (K. Turkowski, "Fast cube root"), with
/// the last bits of the result cut, not rounded. A correctly rounded cube root gives another
/// value in some entries of the table.
fn cube_root(x: f32) -> f32 {
    let bits = x.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127;
    let mut shift = exponent % 3;
    if shift >= 0 {
        shift -= 3;
    }
    let exponent = (exponent - shift) / 3 - 1;
    // 0.125 <= fr < 1
    let fr = f64::from_bits(((shift + 1023) as u64) << 52 | u64::from(bits & 0x7f_ffff) << 29);
    let c = |raw: u64| f64::from_bits(raw);
    let (a1, a2, a3, a4, a5) = (
        c(0x4046a09e6653ba70),
        c(0x406808f46c6116e0),
        c(0x405dca97439cae14),
        c(0x402add70d2827500),
        c(0x3fc4f15f83f55d2d),
    );
    let (a6, a7, a8, a9) = (
        c(0x402d9e20660edb21),
        c(0x4062ff15c0285815),
        c(0x406510d06a8112ce),
        c(0x4040fecbc9e2c375),
    );
    let fr = ((((a1 * fr + a2) * fr + a3) * fr + a4) * fr + a5)
        / ((((a6 * fr + a7) * fr + a8) * fr + a9) * fr + 1.0);
    let mantissa = ((fr.to_bits() & ((1 << 52) - 1)) >> 29) as u32;
    f32::from_bits(((exponent + 127) as u32) << 23 | mantissa)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_colours_have_their_lab_values() {
        // Values of OpenCV 4.10 `cvtColor(COLOR_BGR2LAB)` for 8 bits.
        let lab = Lab::new();
        assert_eq!(lab.lab(0, 0, 0), (0, 128, 128));
        assert_eq!(lab.lab(255, 255, 255), (255, 128, 128));
        assert_eq!(lab.lab(0, 0, 255), (136, 208, 195));
        assert_eq!(lab.lab(140, 230, 240), (231, 119, 173));
        assert_eq!(lab.lab(180, 200, 40), (186, 84, 127));
    }
}
