//! The ground floor opens toward local +Z. One shared mesh per address
//! includes its interior, merchandise and sign. Clear openings between
//! mullions give real parallax without transparent geometry.
use schwartz::{
    math::{v, Quat, TAU, V3, X, Y, Z},
    mesh::{Finish, Mesh},
};

const INK: Finish = Finish(v(0.038, 0.046, 0.076), 5.);
const NAVY: Finish = Finish(v(0.071, 0.116, 0.181), 1.);
const STEEL: Finish = Finish(v(0.238, 0.295, 0.36), 2.);
const ALLOY: Finish = Finish(v(0.516, 0.592, 0.64), 2.);
const BRASS: Finish = Finish(v(0.83, 0.51, 0.22), 2.);
const CEDAR: Finish = Finish(v(0.46, 0.21, 0.104), 5.);
const RUSSET: Finish = Finish(v(0.32, 0.073, 0.069), 1.);
const BONE: Finish = Finish(v(0.88, 0.77, 0.58), 5.);
const RED: Finish = Finish(v(0.93, 0.128, 0.047), 1.);
const MINT: Finish = Finish(v(0.038, 0.605, 0.499), 1.);
const LEAF: Finish = Finish(v(0.097, 0.439, 0.205), 5.);
const CYAN: Finish = Finish(v(0.047, 0.862, 1.), 3.);
const BLUE: Finish = Finish(v(0.069, 0.321, 1.), 3.);
const PINK: Finish = Finish(v(1., 0.036, 0.277), 3.);
const VIOLET: Finish = Finish(v(0.617, 0.145, 1.), 3.);
const AMBER: Finish = Finish(v(1., 0.491, 0.104), 3.);
const VERMILION: Finish = Finish(v(1., 0.102, 0.018), 3.);
const JADE: Finish = Finish(v(0.058, 1., 0.49), 3.);
const ICE: Finish = Finish(v(0.701, 0.893, 1.), 3.);
const PAPER: Finish = Finish(v(1., 0.79, 0.473), 3.);

fn dim(f: Finish, gain: f32) -> Finish {
    Finish(f.0 * gain, f.1)
}

fn panel(m: &mut Mesh, p: V3, w: f32, h: f32, paint: Finish) {
    let a = X * (0.5 * w);
    let b = Y * (0.5 * h);
    m.panel([p - a - b, p + a - b, p + a + b, p - a + b], paint);
}

fn stroke(m: &mut Mesh, p: V3, q: V3, width: f32, f: Finish) {
    let dir = (q - p).norm();
    let rise = Z.cross(dir) * (width * 0.5);
    let cap = dir * (width * 0.3);
    m.panel(
        [
            p - cap - rise,
            q + cap - rise,
            q + cap + rise,
            p - cap + rise,
        ],
        f,
    );
}

fn rim(m: &mut Mesh, p: V3, r: f32, w: f32, f: Finish) {
    let mut prev = X;
    for i in 1..=24 {
        let a = i as f32 * TAU / 24.;
        let next = v(a.cos(), a.sin(), 0.);
        m.panel(
            [
                p + prev * (r - w),
                p + prev * r,
                p + next * r,
                p + next * (r - w),
            ],
            f,
        );
        prev = next;
    }
}

fn pipe(m: &mut Mesh, p: V3, q: V3, radius: f32, coat: Finish) {
    m.tube(p, q, radius, radius, 6, false, coat);
}

// Strokes on a 6 × 8 grid. Each digit pair is (x,y), 99 lifts the pen.
fn marquee(m: &mut Mesh, name: &str, f: Finish) {
    for (i, c) in name.bytes().enumerate() {
        let line: &[u8] = match c {
            b'B' => &[0, 8, 58, 67, 65, 54, 4, 99, 54, 63, 61, 50, 0],
            b'A' => &[0, 6, 28, 48, 66, 60, 99, 3, 63],
            b'D' => &[0, 8, 48, 66, 62, 40, 0],
            b'E' => &[68, 8, 0, 60, 99, 4, 44],
            b'I' => &[10, 50, 99, 30, 38, 99, 18, 58],
            b'K' => &[0, 8, 99, 68, 4, 60],
            b'L' => &[8, 0, 60],
            b'M' => &[0, 8, 34, 68, 60],
            b'N' => &[0, 8, 60, 68],
            b'O' => &[10, 1, 7, 18, 58, 67, 61, 50, 10],
            b'P' => &[0, 8, 58, 67, 65, 54, 4],
            b'R' => &[0, 8, 58, 67, 65, 54, 4, 99, 24, 60],
            b'S' => &[68, 18, 7, 5, 14, 54, 63, 61, 50, 0],
            b'T' => &[8, 68, 99, 38, 30],
            b'U' => &[8, 1, 10, 50, 61, 68],
            b'V' => &[8, 5, 30, 65, 68],
            b'X' => &[8, 60, 99, 0, 68],
            _ => unreachable!("sign alphabet"),
        };
        let x = (i as f32 - (name.len() - 1) as f32 * 0.5) * 0.75;
        let point = |k: u8| {
            v(
                x + (f32::from(k / 10) - 3.) * 0.069,
                3.407 + (f32::from(k % 10) - 4.) * 0.056,
                1.819,
            )
        };
        for pair in line.windows(2) {
            if !pair.contains(&99) {
                stroke(m, point(pair[0]), point(pair[1]), 0.049, f);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Front {
    name: &'static str,
    trim: Finish,
    light: Finish,
    accent: Finish,
    interior: fn(&mut Mesh),
}

fn shell(m: &mut Mesh, f: Front, i: usize) {
    // Split the block into real jambs, slab, soffit and back wall.
    m.cuboid(v(0., -0.002, -1.90), v(8.184, 0.316, 4.84), NAVY);
    m.cuboid(v(0., 1.61, -4.08), v(8.184, 3.11, 0.48), INK);
    m.cuboid(v(0., 5.73, -2.16), v(8.184, 5.30, 4.32), NAVY);
    for s in [-1., 1.] {
        m.cuboid(v(s * 3.911, 1.6, -1.855), v(0.362, 3.18, 4.28), STEEL);
        m.cuboid(v(s * 3.868, 1.69, 0.37), v(0.306, 3.07, 0.207), f.trim);
        m.cuboid(
            v(s * 3.802, 1.74, 0.496),
            v(0.045, 2.52, 0.059),
            dim(f.light, 0.57),
        );
        for y in [0.431, 2.813] {
            m.cuboid(v(s * 3.87, y, 0.37), v(0.386, 0.148, 0.316), ALLOY);
        }
    }
    // Light spilling through the transom and onto the side walls.
    let warm = i == 0 || i == 3 || i == 4;
    let back = if warm { PAPER } else { f.accent };
    for j in -5..=5 {
        let p = v(j as f32 * 0.668, 1.54, -3.827);
        let ambient = if warm { 0.305 } else { 0.179 };
        let shade = ambient + ((j + 5) % 4) as f32 * 0.046;
        panel(m, p, 0.61, 2.56, dim(back, shade));
        for y in [0.62, 1.02, 1.98, 2.4] {
            panel(m, v(p.x, y, -3.808), 0.626, 0.046, NAVY);
        }
    }
    for j in -2..=2 {
        let z = j as f32 * 0.75 - 1.6;
        m.cuboid(v(0., 3.034, z), v(7.46, 0.083, 0.115), f.trim);
        if j % 2 == 0 {
            m.cuboid(v(0., 2.978, z), v(6.39, 0.046, 0.072), dim(back, 0.56));
        }
    }
    // A sliding entrance and a transom over a separate display opening.
    let handle = if warm { BRASS } else { ALLOY };
    for x in [-3.61, -2.184, -1.976, 3.61] {
        m.cuboid(v(x, 1.612, 0.066), v(0.098, 2.962, 0.218), f.trim);
        panel(m, v(x, 1.87, 0.187), 0.024, 2.08, handle);
    }
    m.cuboid(v(-2.898, 0.236, 0.245), v(1.482, 0.14, 0.591), handle);
    m.cuboid(v(-2.898, 0.567, 0.076), v(1.35, 0.524, 0.118), f.trim);
    for y in [0.858, 2.171, 2.645] {
        m.cuboid(v(-2.898, y, 0.066), v(1.353, 0.074, 0.194), f.trim);
    }
    for x in [-3.293, -2.925, -2.557] {
        m.cuboid(v(x, 1.747, 0.051), v(0.026, 1.799, 0.07), handle);
    }
    m.cuboid(v(-2.298, 1.52, 0.066), v(0.071, 1.283, 0.113), f.trim);
    m.rod(
        v(-2.298, 0.995, 0.221),
        v(-2.298, 1.557, 0.221),
        0.031,
        6,
        handle,
    );
    for y in [1.01, 1.541] {
        m.cuboid(v(-2.298, y, 0.151), v(0.054, 0.046, 0.135), handle);
    }
    panel(
        m,
        v(-2.898, 2.836, 0.061),
        1.312,
        0.269,
        dim(f.accent, 0.49),
    );
    m.cuboid(v(0.8, 0.246, 0.104), v(5.58, 0.176, 0.45), NAVY);
    m.cuboid(v(0.8, 0.358, 0.137), v(5.597, 0.06, 0.546), handle);
    m.cuboid(v(0.8, 2.856, 0.039), v(5.58, 0.11, 0.227), f.trim);
    for j in 0..12 {
        m.cuboid(
            v(-1.689 + j as f32 * 0.45, 2.974, 0.031),
            v(0.048, 0.138, 0.205),
            handle,
        );
    }
    // Backlit marquee at the lip of a deep canopy.
    m.cuboid(v(0., 3.313, 0.83), v(8.017, 0.54, 1.836), f.trim);
    m.cuboid(v(0., 3.407, 1.752), v(7.979, 0.672, 0.099), INK);
    for y in [3.086, 3.728] {
        m.cuboid(v(0., y, 1.775), v(8.039, 0.057, 0.094), dim(f.light, 0.79));
    }
    for s in [-1., 1.] {
        for j in 0..3 {
            let w = 1.054 - j as f32 * 0.168;
            panel(
                m,
                v((3.826 - w * 0.5) * s, 3.544 - j as f32 * 0.129, 1.817),
                w,
                0.044,
                f.accent,
            );
        }
        m.cuboid(
            v(s * 1.942, 3.013, 1.213),
            v(3.71, 0.059, 0.088),
            dim(back, 0.689),
        );
    }
    marquee(m, f.name, f.light);
    penthouse(m, f, i);
}

fn penthouse(m: &mut Mesh, f: Front, i: usize) {
    // A service gallery separates the street from the residential tower.
    let glow = if i.is_multiple_of(2) { f.accent } else { PAPER };
    m.cuboid(v(0., 5.993, 0.11), v(6.87, 3.772, 0.268), INK);
    for s in [-1., 1.] {
        let x = s * 2.88;
        for dx in [-0.28, 0.28] {
            pipe(m, v(x + dx, 4.1, 0.61), v(x + dx, 7.99, 0.61), 0.084, STEEL);
        }
        let p = v(x, 5.57, 0.511);
        m.cuboid(p, v(1.487, 1.289, 0.597), STEEL);
        panel(m, p + Z * 0.31, 1.38, 1.171, INK);
        rim(m, p + Z * 0.325, 0.508, 0.054, ALLOY);
        for j in 0..6 {
            let n = Quat::axis(Z, TAU * j as f32 / 6.).rotate(Y);
            stroke(
                m,
                p + Z * 0.347 + n * 0.139,
                p + Z * 0.347 + n * 0.372 + Z.cross(n) * 0.136,
                0.121,
                STEEL,
            );
        }
        panel(m, p + v(0.554 * s, 0.418, 0.333), 0.08, 0.118, VERMILION);
        for y in [4.876, 6.27, 7.421] {
            m.cuboid(v(x, y, 0.619), v(1.522, 0.084, 0.249), NAVY);
        }
        m.cuboid(v(s * 3.828, 5.86, 0.346), v(0.235, 4.391, 0.787), STEEL);
        m.cuboid(
            v(s * 3.83, 5.39, 0.769),
            v(0.07, 2.14, 0.058),
            dim(f.accent, 0.39),
        );
    }
    for k in -2..=2 {
        let p = v(k as f32 * 0.817, 5.948, 0.261);
        let tint = if (k + 2 + i as i32) % 3 == 0 {
            NAVY
        } else {
            dim(glow, 0.22)
        };
        panel(m, p, 0.739, 3.041, tint);
        for y in [4.916, 6.946, 7.238] {
            panel(m, v(p.x, y, 0.281), 0.746, 0.064, STEEL);
        }
    }
    m.cuboid(v(0., 4.18, 0.456), v(4.393, 0.22, 0.93), f.trim);
    m.cuboid(v(0., 5.16, 0.848), v(4.26, 0.089, 0.097), ALLOY);
    for j in -6..=6 {
        m.cuboid(
            v(j as f32 * 0.346, 4.67, 0.845),
            v(0.039, 0.896, 0.039),
            STEEL,
        );
    }
    m.cuboid(v(0., 8.26, 0.268), v(8.186, 0.457, 1.3), NAVY);
    m.cuboid(
        v(0., 8.293, 0.929),
        v(7.922, 0.099, 0.088),
        dim(f.light, 0.668),
    );
}
// Corrugated paper shades have a warm core, dark hoops and a tassel.
fn lantern(m: &mut Mesh, x: f32, z: f32, h: f32, shade: Finish) {
    let a = v(x, h, z);
    pipe(m, a + Y * 0.28, v(x, 3.073, z), 0.015, INK);
    for (low, high, r, s) in [
        (-0.339, -0.244, 0.109, 0.184),
        (-0.244, 0.226, 0.184, 0.184),
        (0.226, 0.339, 0.184, 0.109),
    ] {
        m.tube(a + Y * low, a + Y * high, r, s, 8, false, shade);
    }
    for y in [-0.338, 0.338] {
        m.tube(
            a + Y * (y - 0.035),
            a + Y * (y + 0.035),
            0.117,
            0.117,
            6,
            false,
            INK,
        );
    }
    for y in [-0.195, 0.195] {
        m.tube(
            a + Y * y,
            a + Y * (y + 0.017),
            0.19,
            0.19,
            10,
            false,
            dim(RUSSET, 0.77),
        );
    }
    pipe(m, a - Y * 0.375, a - Y * 0.478, 0.021, RED);
    for sign in [-1., 1.] {
        let q = a + Z * 0.193;
        stroke(m, q + Y * 0.1, q + X * (0.076 * sign), 0.026, RUSSET);
        stroke(m, q - Y * 0.1, q + X * (0.076 * sign), 0.026, RUSSET);
    }
}

fn bar(m: &mut Mesh, trim: Finish, lacquer: Finish, glow: Finish) {
    m.cuboid(v(0.82, 0.63, -0.92), v(5.41, 0.981, 0.81), lacquer);
    m.cuboid(v(0.82, 1.161, -0.842), v(5.51, 0.092, 1.023), trim);
    m.cuboid(
        v(0.82, 1.098, -0.478),
        v(5.384, 0.041, 0.081),
        dim(glow, 0.52),
    );
    for j in -9..=9 {
        let x = 0.82 + j as f32 * 0.271;
        m.cuboid(v(x, 0.719, -0.48), v(0.103, 0.659, 0.08), dim(trim, 0.76));
    }
    for j in -2..=2 {
        let p = v(0.82 + j as f32 * 1.048, 0., 0.829);
        m.tube(p + Y * 0.144, p + Y * 0.209, 0.206, 0.146, 8, true, STEEL);
        pipe(m, p + Y * 0.204, p + Y * 0.782, 0.054, BRASS);
        m.tube(
            p + Y * 0.763,
            p + Y * 0.812,
            0.215,
            0.239,
            8,
            false,
            dim(glow, 0.456),
        );
        m.rod(p + Y * 0.812, p + Y * 0.904, 0.234, 8, lacquer);
    }
    m.cuboid(v(0., 0.711, -3.17), v(7.43, 1.11, 1.11), trim);
    m.cuboid(v(0., 1.288, -3.127), v(7.44, 0.08, 1.219), lacquer);
    // Bottles at two depths against warm backlit shoji.
    for j in -7..=7 {
        let x = j as f32 * 0.427;
        let p = v(x, 1.33, -3.348 + 0.331 * (j % 2) as f32);
        let f = [RUSSET, MINT, BRASS, INK][(j + 7) as usize % 4];
        let h = 0.278 + (j % 3) as f32 * 0.033;
        pipe(m, p, p + Y * h, 0.084, f);
        m.tube(p + Y * h, p + Y * (h + 0.051), 0.084, 0.039, 6, false, f);
        pipe(m, p + Y * (h + 0.051), p + Y * (h + 0.148), 0.039, f);
        panel(m, p + v(0., 0.128, 0.087), 0.125, 0.114, dim(PAPER, 0.434));
    }
}

fn sushi(m: &mut Mesh) {
    bar(m, BRASS, NAVY, PINK);
    // Individual lacquer trays, rice and salmon under an open brass hood.
    for j in -2..=2 {
        let x = 0.82 + j as f32 * 1.042;
        let p = v(x, 1.225, -0.634);
        m.cuboid(p, v(0.609, 0.04, 0.312), INK);
        for k in -1..=1 {
            let at = p + X * (k as f32 * 0.172);
            m.cuboid(at + Y * 0.063, v(0.125, 0.071, 0.153), BONE);
            m.cuboid(
                at + Y * 0.112,
                v(0.138, 0.034, 0.204),
                if k == 0 { MINT } else { RED },
            );
        }
    }
    m.cuboid(v(0.84, 2.067, -0.63), v(5.568, 0.061, 0.571), BRASS);
    for x in [-1.829, 0.217, 2.279, 3.509] {
        m.cuboid(v(x, 1.611, -0.418), v(0.035, 0.84, 0.035), BRASS);
    }
    for (j, x) in [-2.919, -1.47, 2.79].into_iter().enumerate() {
        lantern(m, x, 0.932, 2.431 + j as f32 * 0.057, dim(PAPER, 0.69));
    }
    // A koi on indigo split curtains.
    for j in -2..=2 {
        let h = if j % 2 == 0 { 0.677 } else { 0.624 };
        m.cuboid(
            v(0.692 + j as f32 * 0.55, 3.001 - h * 0.5, 0.611),
            v(0.51, h, 0.041),
            NAVY,
        );
    }
    let p = v(0.685, 2.638, 0.649);
    for y in [-1., 1.] {
        let a = p + X * 0.403;
        let b = p + v(-0.02, y * 0.138, 0.);
        let c = p - X * 0.44;
        stroke(m, a, b, 0.036, PAPER);
        stroke(m, b, c, 0.036, PAPER);
        stroke(m, c, c + v(-0.213, y * 0.146, 0.), 0.042, AMBER);
    }
    panel(m, p + X * 0.184, 0.057, 0.053, PINK);
}

fn ramen(m: &mut Mesh) {
    bar(m, CEDAR, RUSSET, AMBER);
    for j in -2..=2 {
        let p = v(0.82 + j as f32 * 1.048, 1.209, -0.598);
        m.tube(p, p + Y * 0.161, 0.083, 0.207, 10, true, BONE);
        m.rod(p + Y * 0.16, p + Y * 0.171, 0.184, 10, dim(AMBER, 0.35));
        for x in [-0.055, 0.033] {
            pipe(
                m,
                p + X * x + Y * 0.161,
                p + v(x * 1.86 + 0.11, 0.456, 0.073),
                0.011,
                INK,
            );
        }
    }
    for j in -3..=3 {
        let h = 2.529 - 0.148 * (j as f32 * 0.89).cos();
        lantern(
            m,
            j as f32 * 1.068,
            1.042,
            h,
            if j % 2 == 0 {
                dim(VERMILION, 0.77)
            } else {
                dim(AMBER, 0.69)
            },
        );
    }
    for j in -7..=7 {
        let p = v(j as f32 * 0.463, 2.395, -2.631);
        m.cuboid(p, v(0.418, 0.857, 0.04), dim(PAPER, 0.492));
        for k in 0..4 {
            panel(
                m,
                p + v(0., 0.242 - 0.132 * k as f32, 0.034),
                if (k + j) % 2 == 0 { 0.227 } else { 0.151 },
                0.057,
                INK,
            );
        }
        panel(m, p + v(0., -0.312, 0.034), 0.118, 0.108, RUSSET);
    }
}

fn stereo(m: &mut Mesh) {
    // Layered studio monitors flank an equalizer and a wall of components.
    for x in [-1.23, 2.87] {
        m.cuboid(v(x, 1.436, -0.971), v(1.104, 2.477, 1.063), NAVY);
        for (h, r) in [(0.925, 0.472), (1.884, 0.366), (2.422, 0.133)] {
            let p = v(x, h, -0.424);
            m.tube(p, p + Z * 0.139, r, r * 0.806, 16, false, INK);
            rim(
                m,
                p + Z * 0.145,
                r * 0.83,
                0.031,
                if h < 1. { CYAN } else { VIOLET },
            );
            m.tube(
                p + Z * 0.125,
                p + Z * 0.051,
                r * 0.757,
                r * 0.196,
                16,
                false,
                STEEL,
            );
            m.rod(p + Z * 0.041, p + Z * 0.168, r * 0.201, 12, ALLOY);
        }
    }
    let q = v(0.822, 1.969, -2.08);
    m.cuboid(q, v(2.964, 1.492, 0.42), INK);
    for j in -9..=9 {
        let h = 0.168 + 0.854 * (j as f32 * 1.719).cos().abs();
        let p = q + v(j as f32 * 0.14, -0.611, 0.232);
        panel(m, p + Y * (h * 0.5), 0.086, h, dim(CYAN, 0.57));
        panel(m, p + Y * (h + 0.081), 0.086, 0.073, PINK);
    }
    for k in 0..4 {
        let p = v(0.831, 0.392 + k as f32 * 0.251, -0.939);
        m.cuboid(p, v(2.828, 0.229, 0.873), STEEL);
        for x in [-0.908, 0.32, 0.567, 0.815, 1.11] {
            let knob = p + v(x, 0., 0.434);
            m.rod(
                knob,
                knob + Z * 0.095,
                0.078,
                8,
                if x < 0. { ALLOY } else { INK },
            );
        }
        panel(m, p + v(-0.336, 0., 0.449), 0.69, 0.128, dim(BLUE, 0.54));
        for j in 0..5 {
            panel(
                m,
                p + v(-0.562 + j as f32 * 0.111, 0., 0.461),
                0.056,
                0.057,
                CYAN,
            );
        }
    }
    for x in [-0.584, 2.23] {
        m.cuboid(v(x, 1.57, 0.037), v(0.061, 2.48, 0.071), ALLOY);
    }
}
fn garage(m: &mut Mesh, light: Finish) {
    for s in [-1., 1.] {
        let p = v(0.82 + s * 2.319, 1.411, -1.06);
        m.cuboid(p, v(0.364, 2.573, 0.584), STEEL);
        m.cuboid(p + Z * 0.326, v(0.118, 2.479, 0.083), INK);
        m.cuboid(p + Z * 0.386, v(0.04, 2.046, 0.023), dim(light, 0.48));
        let rack = v(0.82 + s * 1.711, 0.89, -2.974);
        m.cuboid(rack, v(1.64, 1.421, 0.867), RED);
        for j in -2..=2 {
            panel(m, rack + v(0., j as f32 * 0.242, 0.452), 1.46, 0.203, NAVY);
            panel(
                m,
                rack + v(0., j as f32 * 0.242 + 0.022, 0.463),
                0.488,
                0.039,
                ALLOY,
            );
        }
    }
    for j in 0..4 {
        m.cuboid(
            v(0.805, 2.976 - j as f32 * 0.122, 0.268),
            v(5.493, 0.107, 0.151),
            STEEL,
        );
    }
    m.cuboid(v(0.805, 2.461, 0.283), v(5.527, 0.172, 0.159), INK);
    for j in -10..=10 {
        let p = v(0.81 + j as f32 * 0.257, 2.463, 0.378);
        stroke(
            m,
            p - v(0.058, 0.059, 0.),
            p + v(0.058, 0.059, 0.),
            0.083,
            dim(light, 0.652),
        );
    }
}

fn wheel(m: &mut Mesh, p: V3, r: f32, light: Finish) {
    m.torus(p, r * 0.824, r * 0.19, 24, 6, INK);
    let rim_center = p + Z * (r * 0.211);
    rim(m, rim_center, r * 0.769, r * 0.063, light);
    rim(m, rim_center + Z * 0.012, r * 0.58, r * 0.063, STEEL);
    m.rod(p - Z * 0.079, p + Z * 0.167, 0.181 * r, 10, ALLOY);
    for i in 0..8 {
        let n = Quat::axis(Z, TAU * i as f32 / 8.).rotate(Y);
        let a = p + n * (r * 0.105);
        let b = rim_center + n * (r * 0.73) + Z.cross(n) * (r * 0.175);
        pipe(m, a, b, 0.038 * r, ALLOY);
    }
}

fn mechanic(m: &mut Mesh) {
    garage(m, AMBER);
    // A compact coupe on a twin-post lift, facing the street.
    let p = v(0.775, 0.83, -0.442);
    m.cuboid(p + v(0., -0.321, -1.063), v(2.921, 0.187, 2.892), INK);
    m.cuboid(p + v(0., -0.349, 0.409), v(2.767, 0.042, 0.045), AMBER);
    m.cuboid(p + v(0., 0.246, -1.526), v(2.066, 0.557, 3.257), RED);
    m.cuboid(p + v(0., 0.281, -0.911), v(1.941, 0.731, 0.633), RED);
    m.cuboid(p + v(0., 0.133, 0.113), v(2.338, 0.353, 0.231), RUSSET);
    m.cuboid(p + v(0., -0.038, 0.153), v(2.462, 0.083, 0.309), INK);
    m.cuboid(p + v(0., 0.143, 0.253), v(1.102, 0.214, 0.078), INK);
    m.cuboid(p + v(0., 0.122, 0.309), v(0.57, 0.172, 0.043), BONE);
    // The windscreen is recessed between the two painted roof pillars.
    let base = p + v(0., 0.535, -0.712);
    let top = p + v(0., 1.097, -1.558);
    m.panel([base - X, base + X, top + X * 0.81, top - X * 0.81], NAVY);
    m.cuboid(top - Z * 0.644, v(1.726, 0.106, 1.32), RED);
    for s in [-1., 1.] {
        pipe(m, base + X * s, top + X * (0.814 * s), 0.061, RED);
        pipe(
            m,
            base + X * (s * 0.672) + Y * 0.014,
            top + X * (s * 0.25) + Y * 0.013,
            0.019,
            dim(CYAN, 0.32),
        );
        m.cuboid(p + v(s * 1.148, 0.631, -0.754), v(0.291, 0.119, 0.223), RED);
        m.cuboid(p + v(s * 0.925, 0.419, 0.105), v(0.538, 0.199, 0.218), INK);
        for y in [0.387, 0.461] {
            m.cuboid(p + v(s * 0.932, y, 0.226), v(0.449, 0.044, 0.056), ICE);
        }
        m.cuboid(
            p + v(s * 0.919, 0.146, 0.262),
            v(0.274, 0.071, 0.062),
            AMBER,
        );
        for z in [-0.654, -2.712] {
            let at = p + X * (s * 1.018) + Z * z;
            m.rod(at - X * 0.145, at + X * 0.145, 0.304, 14, INK);
        }
        m.cuboid(p + v(s * 0.526, 0.534, -0.373), v(0.185, 0.044, 0.626), INK);
    }
    wheel(m, v(-2.87, 1.057, -1.737), 0.55, dim(AMBER, 0.73));
}

fn moto(m: &mut Mesh) {
    garage(m, JADE);
    let p = v(0.81, 1.113, -0.495);
    m.cuboid(p - Y * 0.811, v(4.241, 0.229, 1.191), STEEL);
    m.cuboid(p - Y * 0.653, v(4.403, 0.125, 1.284), INK);
    m.cuboid(p + v(0., -0.668, 0.663), v(4.187, 0.062, 0.042), JADE);
    let rear = p - X * 1.28;
    let front = p + X * 1.28;
    for center in [front, rear] {
        wheel(m, center, 0.588, CYAN);
    }
    let nose = p + v(0.704, 0.894, 0.);
    let pivot = p - X * 0.131;
    for z in [-0.201, 0.201] {
        pipe(m, rear + Z * z, pivot + Z * z, 0.062, ALLOY);
        pipe(m, front + Z * z, nose + Z * z, 0.056, BRASS);
        pipe(m, pivot + Z * z, nose + Z * z, 0.054, MINT);
        pipe(m, pivot + Z * z, p + v(-0.962, 0.668, z), 0.047, MINT);
    }
    m.cuboid(p + Y * 0.174, v(0.741, 0.592, 0.481), STEEL);
    m.cuboid(p + Y * 0.594, v(1.393, 0.194, 0.479), INK);
    m.block(
        p + v(-0.958, 0.685, 0.),
        v(1.005, 0.197, 0.39),
        Quat::axis(Z, -0.191),
        NAVY,
    );
    m.block(
        p + v(0.384, 0.617, 0.),
        v(1.122, 0.337, 0.592),
        Quat::axis(Z, 0.223),
        MINT,
    );
    m.block(
        p + v(0.424, 0.536, 0.308),
        v(0.962, 0.042, 0.042),
        Quat::axis(Z, 0.223),
        JADE,
    );
    m.block(
        p + v(-0.765, 0.215, 0.281),
        v(1.173, 0.166, 0.186),
        Quat::axis(Z, -0.27),
        ALLOY,
    );
    m.cuboid(p + v(-1.419, 0.81, 0.037), v(0.152, 0.083, 0.409), PINK);
    m.cuboid(nose + v(0.199, -0.106, 0.), v(0.309, 0.149, 0.44), ICE);
    pipe(m, nose + Z * 0.527, nose - Z * 0.527, 0.031, INK);
    m.rod(p + Z * 0.225, p + Z * 0.333, 0.237, 12, INK);
    rim(m, p + Z * 0.339, 0.211, 0.026, JADE);
    for j in 0..4 {
        m.cuboid(
            p + v(0.143, 0.192 + j as f32 * 0.056, 0.257),
            v(0.346, 0.033, 0.034),
            ALLOY,
        );
    }
}
fn plant(m: &mut Mesh, p: V3, h: f32, blossom: Finish, seed: usize) {
    m.tube(
        p,
        p + Y * 0.244,
        0.118,
        0.194,
        7,
        true,
        if seed.is_multiple_of(2) { CEDAR } else { MINT },
    );
    let main = p + Y * 0.24;
    let end = main + v(0.094, h, 0.);
    pipe(m, main, end, 0.016, dim(JADE, 0.322));
    for j in 0..8 {
        let q = Quat::axis(Y, (j * 7 + seed) as f32 * 1.814);
        let side = q.rotate(X) * 0.073;
        let a = main + (end - main) * (j as f32 * 0.089);
        let tip = a + q.rotate(Z * 0.302) + Y * (h * 0.33);
        let mid = (tip + a) * 0.5 + Y * 0.063;
        let tint = if j % 3 == 0 {
            dim(JADE, 0.27)
        } else {
            dim(LEAF, 0.61 + 0.07 * j as f32)
        };
        m.panel([a, mid + side, tip, mid - side], tint);
    }
    for j in 0..6 {
        let n = Quat::axis(Z, TAU * j as f32 / 6.).rotate(Y);
        let a = end + n * 0.076;
        let side = Z.cross(n) * 0.044;
        m.panel([end, a - side, end + n * 0.138, a + side], blossom);
    }
    panel(m, end + Z * 0.011, 0.057, 0.057, PAPER);
}

fn florist(m: &mut Mesh) {
    let flowers = [
        dim(PINK, 0.74),
        dim(VIOLET, 0.66),
        dim(AMBER, 0.91),
        dim(PAPER, 0.61),
    ];
    for j in 0..3 {
        let shelf = v(0.812, 0.469 + j as f32 * 0.657, 0.644 - j as f32 * 1.26);
        m.cuboid(shelf - Y * 0.146, v(5.246, 0.29, 0.65), CEDAR);
        m.cuboid(
            shelf + v(0., -0.055, 0.338),
            v(5.246, 0.046, 0.041),
            dim(JADE, 0.558),
        );
        for x in 0..8 {
            let at = shelf + X * ((x as f32 - 3.5) * 0.646);
            let seed = 5 * x + 3 * j;
            let h = 0.257 + (seed % 7) as f32 * 0.049;
            plant(m, at, h, flowers[seed % 4], seed);
        }
    }
    for x in [-1.526, 0.831, 3.187] {
        let p = v(x, 1.576, -1.873);
        m.cuboid(p, v(0.086, 2.911, 0.12), MINT);
        m.cuboid(p + v(0., 0.923, 1.322), v(0.071, 0.118, 3.263), STEEL);
    }
    for j in 0..4 {
        let x = 0.8 + (j as f32 - 1.5) * 1.439;
        pipe(m, v(x, 3.02, 0.878), v(x, 2.612, 0.878), 0.012, BRASS);
        m.tube(
            v(x, 2.397, 0.878),
            v(x, 2.642, 0.878),
            0.241,
            0.061,
            8,
            true,
            dim(PAPER, 0.65),
        );
    }
}

fn games(m: &mut Mesh) {
    // Recessed screens and slanted joystick decks under neon hoods.
    for (j, light) in [PINK, CYAN, AMBER, VIOLET].into_iter().enumerate() {
        let p = v(-1.178 + j as f32 * 1.321, 0., -0.926);
        m.cuboid(p + Y * 1.353, v(1.122, 2.382, 0.951), NAVY);
        m.cuboid(
            p + v(0., 2.419, 0.551),
            v(1.16, 0.231, 0.181),
            dim(light, 0.758),
        );
        let face = p + v(0., 1.806, 0.489);
        panel(m, face, 0.881, 0.788, INK);
        // Perspective road, scan lines and a pixelated sun.
        for k in -2..=2 {
            stroke(
                m,
                face + v(k as f32 * 0.184, -0.322, 0.015),
                face + v(k as f32 * 0.039, -0.009, 0.015),
                0.019,
                light,
            );
        }
        for y in [-0.29, -0.153, -0.071, -0.031] {
            panel(m, face + v(0., y, 0.018), 0.819, 0.017, light);
        }
        for k in -3..=3 {
            let w = (1. - (k as f32 * 0.29).powi(2)).sqrt();
            panel(
                m,
                face + v(0., 0.173 + k as f32 * 0.039, 0.022),
                w * 0.296,
                0.026,
                AMBER,
            );
        }
        for s in [-1., 1.] {
            m.cuboid(p + v(0.521 * s, 1.825, 0.496), v(0.08, 0.945, 0.238), STEEL);
            m.cuboid(p + v(0.55 * s, 1.328, 0.627), v(0.033, 1.981, 0.079), light);
        }
        m.cuboid(p + v(0., 1.247, 0.629), v(1.136, 0.206, 0.53), STEEL);
        m.rod(
            p + v(-0.253, 1.34, 0.767),
            p + v(-0.253, 1.533, 0.767),
            0.021,
            6,
            ALLOY,
        );
        m.rod(
            p + v(-0.253, 1.509, 0.767),
            p + v(-0.253, 1.605, 0.767),
            0.061,
            8,
            RED,
        );
        for k in 0..3 {
            let a = p + v(0.067 + k as f32 * 0.129, 1.342, 0.781);
            m.rod(
                a,
                a + Y * 0.047,
                0.048,
                6,
                if k == 0 { PAPER } else { light },
            );
        }
        panel(m, p + v(0., 0.719, 0.49), 0.308, 0.436, INK);
        panel(m, p + v(0., 0.832, 0.509), 0.165, 0.041, VERMILION);
    }
    for j in -2..=2 {
        let x = j as f32 * 0.77;
        m.cuboid(
            v(x, 2.846, -0.145),
            v(0.058, 0.089, 3.669),
            dim(VIOLET, 0.631),
        );
    }
}

fn vending(m: &mut Mesh) {
    let drinks = [CYAN, PINK, AMBER, PAPER, JADE, VIOLET];
    for (j, paint) in [RED, NAVY, MINT].into_iter().enumerate() {
        let p = v(-0.906 + j as f32 * 1.726, 0., 0.119);
        m.cuboid(p + Y * 1.354, v(1.519, 2.284, 0.941), paint);
        m.cuboid(p + v(0., 2.508, 0.011), v(1.568, 0.107, 1.042), STEEL);
        let front = p + Z * 0.494;
        panel(m, front + Y * 1.798, 1.347, 1.084, INK);
        panel(m, front + Y * 2.412, 1.286, 0.097, ICE);
        for k in 0..3 {
            let shelf = front + Y * (1.297 + k as f32 * 0.339);
            m.cuboid(shelf, v(1.308, 0.07, 0.123), STEEL);
            for h in 0..7 {
                let can = shelf + v((h as f32 - 3.) * 0.177, 0.176, 0.029);
                let shade = dim(drinks[(h + 2 * k + 3 * j) % drinks.len()], 0.44);
                panel(m, can, 0.121, 0.216, shade);
                panel(m, can + v(0., 0.016, 0.012), 0.103, 0.029, PAPER);
                panel(m, can + v(0., -0.177, 0.042), 0.071, 0.021, JADE);
            }
        }
        m.cuboid(front + Y * 0.602, v(1.027, 0.286, 0.169), STEEL);
        panel(m, front + v(0., 0.622, 0.097), 0.868, 0.15, INK);
        panel(m, front + v(0.377, 1.01, 0.), 0.446, 0.313, INK);
        panel(m, front + v(0.411, 1.054, 0.014), 0.268, 0.068, JADE);
        panel(m, front + v(0.411, 0.949, 0.014), 0.18, 0.031, ALLOY);
        for y in [0.943, 1.042, 1.141] {
            panel(m, front + v(-0.327, y, 0.), 0.426, 0.035, BONE);
        }
        for x in [-0.577, 0.577] {
            m.cuboid(p + v(x, 0.201, 0.), v(0.19, 0.117, 0.594), INK);
        }
    }
    for x in [-2.661, 0.296, 2.538] {
        for y in [0.689, 1.325, 1.961] {
            m.cuboid(v(x, y, -2.066), v(1.574, 0.072, 0.632), STEEL);
            for j in -2..=2 {
                let p = v(x + j as f32 * 0.298, y + 0.263, -2.053);
                m.cuboid(p, v(0.226, 0.427, 0.337), drinks[(j + 2) as usize]);
            }
        }
    }
}

pub(super) fn shop(i: usize) -> Mesh {
    let (name, trim, light, accent, interior): (_, _, _, _, fn(&mut Mesh)) = match i % 8 {
        0 => ("KAI", NAVY, CYAN, PAPER, sushi),
        1 => ("STEREO", STEEL, VIOLET, CYAN, stereo),
        2 => ("APEX", STEEL, AMBER, VERMILION, mechanic),
        3 => ("RAMEN", RUSSET, AMBER, VERMILION, ramen),
        4 => ("BLOOM", MINT, JADE, PINK, florist),
        5 => ("PIXEL", NAVY, PINK, BLUE, games),
        6 => ("MOTO", NAVY, CYAN, JADE, moto),
        _ => ("SODA", RED, PINK, CYAN, vending),
    };
    let f = Front {
        name,
        trim,
        light,
        accent,
        interior,
    };
    let mut m = Mesh::default();
    shell(&mut m, f, i % 8);
    (f.interior)(&mut m);
    m
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_addresses_fit_the_block_and_mesh_budget() {
        let mut bytes = 0;
        let mut triangles = 0;
        for i in 0..8 {
            let m = shop(i);
            let (center, half) = m.bounds();
            assert!((center - v(0., 4.16425, -1.249)).len() < 1e-5, "shop {i}");
            assert!((half - v(4.093, 4.32425, 3.071)).len() < 1e-5, "shop {i}");
            let mut illumination = 0.;
            for &[a, b, c] in m.indices.as_chunks::<3>().0 {
                let [u, v, w] = [a, b, c].map(|k| m.verts[k as usize]);
                let cross = (v.p - u.p).cross(w.p - u.p);
                assert!(cross.len() > 1e-8, "degenerate triangle in shop {i}");
                if u.style == 3. && u.p.y < 3. && u.tint.max_component() > 0.4 {
                    illumination += cross.z.max(0.) * 0.5;
                }
            }
            assert!(
                illumination > 0.25,
                "missing street-level lighting in shop {i}"
            );
            // SCWORLD stores a count pair, twelve floats per vertex and u32 indices.
            bytes += 8 + 48 * m.verts.len() + 4 * m.indices.len();
            triangles += m.indices.len() / 3;
        }
        assert!(bytes <= 3_355_443, "{bytes} bytes exceeds 3.2 MiB");
        assert!(
            triangles <= 8 * 5_000,
            "{triangles} triangles in eight shops"
        );
    }

    #[test]
    fn storefronts_reveal_interior_geometry() {
        // Cast orthographic rays from the street. Counting the nearest
        // triangle catches accidental opaque glazing across the opening.
        for i in 0..8 {
            let m = shop(i);
            let mut visible = 0;
            for x in 0..22 {
                for y in 0..8 {
                    let p = v(-3.52 + 0.331 * x as f32, 0.598 + 0.248 * y as f32, 0.);
                    let mut front = f32::NEG_INFINITY;
                    for &[a, b, c] in m.indices.as_chunks::<3>().0 {
                        let [a, b, c] = [a, b, c].map(|k| m.verts[k as usize].p);
                        let (u, v) = (b - a, c - a);
                        let det = u.cross(v).z;
                        if det.abs() < 1e-8 {
                            continue;
                        }
                        let r = (p - a).cross(v).z / det;
                        let s = u.cross(p - a).z / det;
                        if r >= 0. && s >= 0. && r + s <= 1. {
                            front = front.max(a.z + u.z * r + v.z * s);
                        }
                    }
                    if front.is_finite() && front < -0.5 {
                        visible += 1;
                    }
                }
            }
            assert!(
                visible >= 20,
                "shop {i} has only {visible} sight lines into the room"
            );
        }
    }
}
