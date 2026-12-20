//! Optional SCCARDS1 residual for the three log emission bytes.
//! Every codebook includes exactly the original value for every channel.
fn refine(code: u8, digit: u8, fine: bool) -> f32 {
    let v = digit as f32;
    if code == 0 {
        // A zero byte covers [0, 0.5). Cubic spacing keeps a useful floor.
        return v * v * v * if fine { 0.0015625 } else { 0.00625 };
    }
    let d = v - 2.;
    let bias = if fine { d.clamp(-1., 1.) } else { 0. };
    (code as f32 + 0.1 * (2. * d - bias)).min(255.)
}

#[cfg(feature = "card_guides")]
pub(crate) fn peak(rgb: &[u8], residual: u8) -> f32 {
    let n = residual - 1;
    let code = [n % 5, n / 5 % 5, n / 25 % 5]
        .into_iter()
        .zip(rgb)
        .map(|(digit, &base)| refine(base, digit, n >= 125))
        .fold(0., f32::max);
    (code * (8. / 255.)).exp2() - 1.
}

#[cfg(all(feature = "surfaces", feature = "levels", not(target_arch = "wasm32")))]
pub(super) fn residual(rgb: [u8; 3], light: [f32; 3]) -> u8 {
    // Compare in linear light. Each channel chooses the nearest of five
    // values independently, then the whole texel chooses a codebook.
    let linear = |v: f32| (v as f64 * (8. / 255.)).exp2() - 1.;
    let mut best = f64::INFINITY;
    let mut result = 0;
    for fine in [false, true] {
        let mut packed = if fine { 126 } else { 1 };
        let mut changed = false;
        let mut sum = 0.;
        for c in 0..3 {
            let code = rgb[c];
            let source = light[c].clamp(0., 255.) as f64;
            let zero = if code == 0 { 0 } else { 2 };
            let mut choice = zero;
            let mut nearest = (linear(code as f32) - source).abs();
            for digit in 0..5 {
                let error = (linear(refine(code, digit, fine)) - source).abs();
                if error < nearest {
                    nearest = error;
                    choice = digit;
                }
            }
            packed += choice * [1, 5, 25][c];
            changed |= choice != zero;
            sum += nearest;
        }
        if sum < best {
            result = if changed { packed } else { 0 };
            best = sum;
        }
    }
    result
}
