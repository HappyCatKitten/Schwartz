//! A short-range orbital service tender. The drive bells face +Z.
//! Both meshes share the same frame and mounting points.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

const TILE: Finish = Finish(v(0.93, 0.897, 0.79), 1.);
const CLAY: Finish = Finish(v(0.64, 0.608, 0.515), 1.);
const AMBER: Finish = Finish(v(1., 0.493, 0.062), 1.);
const ORANGE: Finish = Finish(v(0.93, 0.23, 0.055), 13.);
const FRAME: Finish = Finish(v(0.178, 0.208, 0.252), 13.);
const INK: Finish = Finish(v(0.064, 0.079, 0.095), 5.);
const STEEL: Finish = Finish(v(0.36, 0.42, 0.49), 2.);
const SILVER: Finish = Finish(v(0.81, 0.845, 0.87), 11.);
const CU: Finish = Finish(v(0.94, 0.50, 0.213), 10.);
const BRONZE: Finish = Finish(v(0.64, 0.287, 0.104), 10.);
const WINDOW: Finish = Finish(v(0.041, 0.20, 0.31), 15.);
const NAV: Finish = Finish(v(1., 0.301, 0.045), 3.);
const ICE: Finish = Finish(v(0.206, 0.85, 1.), 3.);
const FIELD: Finish = Finish(v(0.035, 0.41, 0.755), 3.);
const ION: Finish = Finish(v(0.065, 0.745, 1.), 14.);
const CORE: Finish = Finish(v(0.605, 0.952, 1.), 14.);

pub(super) fn tender(detail: u8) -> Mesh {
    let high = detail != 0;
    let mut m = if high {
        Mesh::empty(66_000, 150_000)
    } else {
        Mesh::empty(2400, 4800)
    };
    cabin(&mut m, high);
    service_bay(&mut m, high);
    for side in [-1., 1.] {
        mounts(&mut m, side, high);
        // All lathe work uses local Z. Mirror the port engine as a unit,
        // keeping the two cooling fins outboard and winding front-facing.
        let first = m.verts.len();
        let indices = m.indices.len();
        drive(&mut m, high);
        for vertex in &mut m.verts[first..] {
            vertex.p.x = side * (vertex.p.x + 1.12);
            vertex.p.y -= 0.074;
            vertex.n.x *= side;
        }
        if side < 0. {
            for tri in m.indices[indices..].as_chunks_mut::<3>().0 {
                tri.swap(0, 2);
            }
        }
    }
    m
}

// Octagonal stations along the keel. Each gives z, half beam, sill, roof, bevel.
fn station([z, w, b, t, c]: [f32; 5]) -> [V3; 8] {
    [
        v(w - c, b, z),
        v(w, b + c, z),
        v(w, t - c, z),
        v(w - c, t, z),
        v(-w + c, t, z),
        v(-w, t - c, z),
        v(-w, b + c, z),
        v(-w + c, b, z),
    ]
}

fn shell(m: &mut Mesh, origin: V3, stations: &[[f32; 5]], f: Finish) {
    let ring = |i: usize| station(stations[i]).map(|p| p + origin);
    let last = stations.len() - 1;
    let mut a = ring(0);
    for k in 1..=last {
        let b = ring(k);
        for i in 0..8 {
            let j = (i + 1) % 8;
            m.panel([a[i], a[j], b[j], b[i]], f);
        }
        a = b;
    }
    for (i, n) in [(0, -Z), (last, Z)] {
        let mut points = ring(i);
        if i == 0 {
            points.reverse();
        }
        let k = m.verts.len() as u32;
        for p in points {
            m.vertex(p, n, [p.x, p.y], f);
        }
        for j in 1..7 {
            m.tri(k, k + j, k + j + 1);
        }
    }
}

fn case(m: &mut Mesh, p: V3, size: V3, f: Finish) {
    let h = size * 0.5;
    let c = h.x.min(h.y) * 0.31;
    let b = (c * 0.48).min(h.z * 0.38).min(0.026);
    shell(
        m,
        p,
        &[
            [-h.z, h.x - b, b - h.y, h.y - b, c - b * 0.54],
            [b - h.z, h.x, -h.y, h.y, c],
            [h.z - b, h.x, -h.y, h.y, c],
            [h.z, h.x - b, b - h.y, h.y - b, c - b * 0.54],
        ],
        f,
    );
}

fn pipe(m: &mut Mesh, path: &[V3], radius: f32, f: Finish) {
    // Transport the tube frame through the elbows to avoid a twist or a gap.
    let mut x = if (path[1] - path[0]).norm().x.abs() < 0.8 {
        X
    } else {
        Y
    };
    for (i, &p) in path.iter().enumerate() {
        let d = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).norm();
        x = (x - d * x.dot(d)).norm();
        let y = d.cross(x);
        let k = m.verts.len() as u32;
        for j in 0..8 {
            let (s, c) = (j as f32 * TAU / 8.).sin_cos();
            let n = x * c + y * s;
            m.vertex(p + n * radius, n, [i as f32, j as f32 / 8.], f);
        }
        if i > 0 {
            for j in 0..8 {
                let b = k + (j + 1) % 8;
                m.quad(k + j - 8, b - 8, b, k + j);
            }
        }
    }
}

fn cabin(m: &mut Mesh, high: bool) {
    shell(
        m,
        ZERO,
        &[
            [-2.15, 0.282, -0.254, -0.105, 0.056],
            [-2.048, 0.443, -0.345, -0.033, 0.088],
            [-1.756, 0.56, -0.446, 0.091, 0.156],
            [-1.007, 0.586, -0.485, 0.121, 0.173],
            [-0.53, 0.536, -0.456, 0.121, 0.16],
            [-0.34, 0.448, -0.394, 0.096, 0.135],
        ],
        TILE,
    );
    let panes = [
        [-1.91, 0.39, 0.002, 0.088, 0.034],
        [-1.289, 0.47, 0.043, 0.614, 0.142],
        [-0.667, 0.47, 0.043, 0.614, 0.142],
        [-0.434, 0.405, 0.028, 0.326, 0.095],
    ];
    shell(m, ZERO, &panes, WINDOW);
    shell(
        m,
        ZERO,
        &[
            [-0.731, 0.462, 0.056, 0.592, 0.142],
            [-0.663, 0.535, -0.28, 0.628, 0.169],
            [-0.50, 0.544, -0.35, 0.603, 0.161],
            [-0.38, 0.491, -0.31, 0.446, 0.14],
        ],
        CLAY,
    );
    if !high {
        m.cuboid(v(0., -0.18, -2.152), v(0.31, 0.045, 0.009), ICE);
        m.rod(v(0., 0.081, -1.92), v(0., 0.626, -1.274), 0.022, 4, FRAME);
        m.cuboid(v(0., 0.61, -0.94), v(0.631, 0.067, 0.577), TILE);
        return;
    }
    shell(
        m,
        ZERO,
        &[
            [-1.363, 0.257, 0.548, 0.566, 0.007],
            [-1.254, 0.347, 0.554, 0.647, 0.04],
            [-0.72, 0.366, 0.549, 0.661, 0.043],
            [-0.602, 0.324, 0.564, 0.628, 0.028],
        ],
        TILE,
    );
    // Laminated windscreen with a bright outer seal and split front pane.
    for i in [1, 2, 3, 4, 5, 6] {
        let a = station(panes[0])[i];
        let b = station(panes[1])[i];
        let c = station(panes[2])[i];
        m.rod(a, b, 0.018, 6, STEEL);
        m.rod(b, c, 0.017, 6, SILVER);
        m.rod(b, c + (b - c) * 0.967, 0.023, 6, INK);
    }
    for t in [0.16, 0.945] {
        let points =
            std::array::from_fn::<_, 8, _>(|k| station(panes[1])[k].lerp(station(panes[2])[k], t));
        for k in 1..6 {
            m.rod(points[k], points[k + 1], 0.022, 6, FRAME);
        }
    }
    m.rod(v(0., 0.081, -1.92), v(0., 0.626, -1.274), 0.022, 8, FRAME);
    m.rod(v(0., 0.092, -1.915), v(0., 0.634, -1.28), 0.012, 6, SILVER);
    m.rod(
        v(-0.38, 0.078, -1.912),
        v(0.38, 0.078, -1.912),
        0.023,
        8,
        FRAME,
    );
    m.rod(
        v(-0.327, 0.057, -1.921),
        v(0.327, 0.057, -1.921),
        0.009,
        6,
        CLAY,
    );
    case(m, v(0., -0.19, -2.127), v(0.486, 0.127, 0.072), FRAME);
    case(m, v(0., -0.18, -2.171), v(0.293, 0.043, 0.018), ICE);
    case(m, v(0., 0.653, -0.919), v(0.39, 0.051, 0.365), CLAY);
    for j in 0..6 {
        m.cuboid(
            v(0., 0.680, -1.034 + j as f32 * 0.046),
            v(0.287, 0.008, 0.021),
            INK,
        );
    }
    for s in [-1., 1.] {
        case(
            m,
            v(s * 0.535, -0.169, -1.186),
            v(0.142, 0.29, 0.899),
            STEEL,
        );
        case(
            m,
            v(s * 0.61, -0.165, -1.232),
            v(0.039, 0.222, 0.672),
            AMBER,
        );
        m.cuboid(v(s * 0.633, -0.151, -1.223), v(0.012, 0.065, 0.531), INK);
        m.cuboid(v(s * 0.64, -0.15, -1.411), v(0.003, 0.031, 0.121), ICE);
        for j in 0..6 {
            m.block(
                v(s * 0.638, -0.149, -1.262 + j as f32 * 0.049),
                v(0.016, 0.095, 0.023),
                Quat::axis(X, 0.31),
                CU,
            );
        }
        pipe(
            m,
            &[
                v(s * 0.47, -0.28, -1.817),
                v(s * 0.596, -0.327, -1.647),
                v(s * 0.62, -0.329, -1.549),
                v(s * 0.62, -0.329, -0.783),
                v(s * 0.528, -0.29, -0.579),
            ],
            0.021,
            CU,
        );
        for z in [-1.525, -0.834] {
            m.rod(
                v(s * 0.62, -0.329, z - 0.035),
                v(s * 0.62, -0.329, z + 0.035),
                0.034,
                8,
                STEEL,
            );
        }
        let a = v(0.384 * s, -0.199, -2.023);
        m.rod(a + Z * 0.038, a - Z * 0.071, 0.068, 12, FRAME);
        m.rod(a - Z * 0.071, a - Z * 0.079, 0.046, 10, NAV);
        case(
            m,
            v(s * 0.219, -0.438, -1.304),
            v(0.155, 0.135, 0.828),
            FRAME,
        );
        m.cuboid(v(s * 0.219, -0.51, -1.327), v(0.09, 0.016, 0.546), BRONZE);
        m.cuboid(v(s * 0.474, 0.271, -0.978), v(0.024, 0.402, 0.043), FRAME);
        m.cuboid(v(s * 0.489, 0.278, -0.978), v(0.011, 0.313, 0.021), SILVER);
        m.cuboid(v(s * 0.477, 0.141, -0.873), v(0.014, 0.054, 0.137), FRAME);
        m.cuboid(v(s * 0.486, 0.141, -0.854), v(0.008, 0.015, 0.062), ICE);
        let x = s * 0.48;
        pipe(
            m,
            &[
                v(x, 0.205, -0.819),
                v(1.032 * x, 0.207, -0.819),
                v(1.061 * x, 0.226, -0.819),
                v(1.061 * x, 0.293, -0.819),
                v(1.032 * x, 0.314, -0.819),
                v(x, 0.316, -0.819),
            ],
            0.007,
            AMBER,
        );
        m.rod(
            v(0.203 * s, -0.191, -2.151),
            v(0.203 * s, -0.191, -2.169),
            0.016,
            6,
            SILVER,
        );
        m.cuboid(v(s * 0.521, 0.327, -0.568), v(0.012, 0.077, 0.125), ORANGE);
    }
}

fn service_bay(m: &mut Mesh, high: bool) {
    shell(
        m,
        ZERO,
        &[
            [-0.58, 0.44, -0.389, 0.42, 0.121],
            [-0.384, 0.546, -0.423, 0.456, 0.144],
            [0.221, 0.502, -0.436, 0.404, 0.119],
            [1.32, 0.455, -0.413, 0.361, 0.134],
            [1.64, 0.381, -0.329, 0.283, 0.104],
        ],
        FRAME,
    );
    // Two replaceable pressure cassettes on the dorsal sled.
    for z in [0.023, 0.667] {
        if high {
            case(m, v(0., 0.372, z), v(0.755, 0.396, 0.613), TILE);
            case(m, v(0., 0.566, z), v(0.568, 0.052, 0.417), CLAY);
            for s in [-1., 1.] {
                case(m, v(0., 0.39, z + s * 0.181), v(0.791, 0.421, 0.058), STEEL);
                m.cuboid(v(s * 0.164, 0.598, z), v(0.161, 0.008, 0.217), FRAME);
                for i in 0..5 {
                    m.block(
                        v(s * 0.164, 0.609, z + 0.04 * (i as f32 - 2.)),
                        v(0.124, 0.016, 0.024),
                        Quat::axis(X, -0.24),
                        SILVER,
                    );
                }
                pipe(
                    m,
                    &[
                        v(s * 0.276, 0.564, z - 0.115),
                        v(s * 0.276, 0.618, z - 0.106),
                        v(s * 0.276, 0.628, z - 0.084),
                        v(s * 0.276, 0.628, z + 0.084),
                        v(s * 0.276, 0.618, z + 0.106),
                        v(s * 0.276, 0.564, z + 0.115),
                    ],
                    0.014,
                    AMBER,
                );
            }
            m.cuboid(v(0., 0.599, z), v(0.095, 0.012, 0.287), ORANGE);
        } else {
            m.cuboid(v(0., 0.34, z), v(0.75, 0.49, 0.59), TILE);
        }
    }
    // A recessed lock and its external docking frame.
    shell(
        m,
        ZERO,
        &[
            [1.301, 0.45, -0.347, 0.391, 0.121],
            [1.496, 0.446, -0.344, 0.384, 0.118],
            [1.626, 0.371, -0.292, 0.337, 0.089],
        ],
        TILE,
    );

    m.cuboid(v(-0.218, 0.637, -0.424), v(0.082, 0.426, 0.116), FRAME);
    m.cuboid(v(-0.22, 0.846, -0.394), v(0.396, 0.094, 0.1), CLAY);
    m.cuboid(v(-0.346, 0.995, -0.377), v(0.023, 0.289, 0.036), STEEL);
    m.cuboid(v(-0.346, 1.142, -0.377), v(0.027, 0.035, 0.041), NAV);
    if !high {
        m.cuboid(v(0., 0.007, 1.631), v(0.585, 0.478, 0.107), INK);
        m.cuboid(v(0., 0., 1.684), v(0.429, 0.289, 0.016), CLAY);
        m.cuboid(v(0., 0.189, 1.686), v(0.352, 0.036, 0.014), ICE);
        m.cuboid(v(0., -0.201, 1.684), v(0.418, 0.048, 0.021), AMBER);
        return;
    }
    case(m, v(0., 0.008, 1.637), v(0.657, 0.534, 0.055), STEEL);
    case(m, v(0., 0.002, 1.661), v(0.575, 0.436, 0.037), INK);
    case(m, v(0., -0.004, 1.679), v(0.464, 0.308, 0.027), TILE);
    m.cuboid(v(0., 0.192, 1.686), v(0.395, 0.045, 0.009), FRAME);
    m.cuboid(v(0., 0.192, 1.694), v(0.328, 0.017, 0.007), ICE);
    // Painted load-bay number 29, built from narrow strokes on the door.
    for (x, bits) in [(-0.073, 0b1011011), (0.073, 0b1101111)] {
        for (i, (dx, dy, a)) in [
            (0., 0.083, 0.),
            (0.043, 0.042, 1.),
            (0.043, -0.042, 1.),
            (0., -0.083, 0.),
            (-0.043, -0.042, 1.),
            (-0.043, 0.042, 1.),
            (0., 0., 0.),
        ]
        .into_iter()
        .enumerate()
        {
            if bits & (1 << i) != 0 {
                m.block(
                    v(x + dx, dy + 0.009, 1.695),
                    v(if a == 0. { 0.113 } else { 0.062 }, 0.025, 0.004),
                    Quat::axis(Z, a * PI * 0.5),
                    FRAME,
                );
            }
        }
    }
    m.cuboid(v(0., -0.11, 1.695), v(0.266, 0.016, 0.004), ORANGE);
    m.cuboid(v(0., -0.218, 1.678), v(0.425, 0.058, 0.014), AMBER);
    for j in -2..=2 {
        m.block(
            v(j as f32 * 0.073, -0.218, 1.687),
            v(0.035, 0.044, 0.009),
            Quat::axis(Z, -0.39),
            INK,
        );
    }
    for s in [-1., 1.] {
        case(m, v(0.356 * s, 0.409, 1.14), v(0.163, 0.151, 0.37), AMBER);
        case(m, v(0.355 * s, 0.406, 1.315), v(0.145, 0.118, 0.049), INK);
        case(m, v(0.355 * s, 0.406, 1.341), v(0.074, 0.042, 0.011), NAV);
        for j in 0..3 {
            let z = j as f32 * 0.463 - 0.097;
            m.rod(
                v(0.462 * s, -0.202, z - 0.218),
                v(0.462 * s, -0.202, z + 0.219),
                0.168,
                14,
                BRONZE,
            );
            m.rod(
                v(0.462 * s, -0.202, z - 0.19),
                v(0.462 * s, -0.202, z + 0.19),
                0.17,
                14,
                CU,
            );
            for d in [-0.137, 0.137] {
                m.rod(
                    v(0.462 * s, -0.202, z + d),
                    v(0.462 * s, -0.202, z + d + 0.044),
                    0.183,
                    12,
                    STEEL,
                );
            }
        }
        pipe(
            m,
            &[
                v(0.458 * s, -0.214, 1.014),
                v(0.471 * s, -0.208, 1.178),
                v(0.515 * s, -0.172, 1.259),
                v(0.618 * s, -0.111, 1.391),
                v(0.735 * s, -0.107, 1.458),
            ],
            0.047,
            CU,
        );
        pipe(
            m,
            &[
                v(s * 0.232, -0.372, -0.506),
                v(s * 0.274, -0.485, -0.326),
                v(s * 0.304, -0.494, -0.172),
                v(s * 0.304, -0.494, 1.249),
                v(s * 0.304, -0.436, 1.436),
                v(s * 0.264, -0.295, 1.514),
            ],
            0.041,
            STEEL,
        );
        pipe(
            m,
            &[
                v(s * 0.309, 0.418, -0.468),
                v(s * 0.437, 0.494, -0.298),
                v(s * 0.471, 0.496, -0.189),
                v(s * 0.471, 0.496, 0.884),
                v(s * 0.452, 0.459, 1.046),
                v(s * 0.349, 0.334, 1.226),
            ],
            0.035,
            CU,
        );
        for i in 0..4 {
            let z = i as f32 * 0.314 - 0.14;
            case(m, v(s * 0.469, 0.424, z), v(0.096, 0.227, 0.072), STEEL);
            m.cuboid(v(s * 0.469, 0.539, z), v(0.052, 0.009, 0.038), AMBER);
        }
        pipe(
            m,
            &[
                v(s * 0.364, -0.161, 1.581),
                v(s * 0.354, -0.151, 1.675),
                v(s * 0.348, -0.119, 1.698),
                v(s * 0.348, 0.154, 1.698),
                v(s * 0.352, 0.194, 1.676),
                v(s * 0.366, 0.204, 1.586),
            ],
            0.016,
            ORANGE,
        );
        for y in [-0.087, 0.018, 0.123] {
            m.rod(
                v(s * 0.253, y, 1.65),
                v(s * 0.253, y, 1.688),
                0.017,
                6,
                SILVER,
            );
        }
    }
    // Folding telemetry mast, outrigger and antenna elements.
    case(m, v(0., 0.502, -0.413), v(0.649, 0.11, 0.119), STEEL);
    case(m, v(-0.218, 0.611, -0.416), v(0.223, 0.14, 0.164), TILE);
    m.rod(
        v(-0.22, 0.68, -0.425),
        v(-0.22, 0.798, -0.425),
        0.073,
        12,
        CU,
    );
    m.rod(
        v(-0.203, 0.779, -0.405),
        v(0.077, 0.553, -0.401),
        0.024,
        6,
        SILVER,
    );
    case(m, v(-0.205, 0.844, -0.381), v(0.434, 0.125, 0.129), FRAME);
    m.cuboid(v(-0.208, 0.846, -0.311), v(0.34, 0.029, 0.016), ICE);
    case(m, v(0.203, 0.609, -0.406), v(0.151, 0.128, 0.16), ORANGE);
    for j in 0..4 {
        let p = v(-0.269 + j as f32 * 0.063, 0.895, -0.403);
        m.tube(
            p,
            p + Y * (0.212 - j as f32 * 0.04),
            0.011,
            0.005,
            6,
            true,
            SILVER,
        );
        m.rod(p, p + Y * 0.037, 0.017, 6, BRONZE);
    }
    for j in 0..2 {
        let p = v(0.173 + j as f32 * 0.052, 0.665, -0.404);
        m.tube(
            p,
            p + Y * (0.161 + j as f32 * 0.085),
            0.014,
            0.005,
            6,
            true,
            SILVER,
        );
    }
    case(m, v(0., 0.368, 1.183), v(0.48, 0.161, 0.415), FRAME);
    for i in 0..7 {
        m.block(
            v(0., 0.454, 1.022 + i as f32 * 0.05),
            v(0.348, 0.03, 0.021),
            Quat::axis(X, -0.57),
            STEEL,
        );
    }
}

fn mounts(m: &mut Mesh, s: f32, high: bool) {
    for z in [-0.332, 1.028] {
        m.block(
            v(0.671 * s, 0.071, z),
            v(0.7, 0.221, 0.214),
            Quat::axis(Z, -0.128 * s),
            CLAY,
        );
        m.block(
            v(0.598 * s, -0.305, z),
            v(0.531, 0.124, 0.171),
            Quat::axis(Z, 0.316 * s),
            STEEL,
        );
        if high {
            case(m, v(0.561 * s, 0.102, z), v(0.158, 0.378, 0.251), AMBER);
            case(m, v(0.72 * s, 0.07, z), v(0.144, 0.35, 0.258), FRAME);
            m.cuboid(v(0.554 * s, 0.286, z), v(0.067, 0.029, 0.172), INK);
            for y in [-0.158, 0.236] {
                let p = v(s * 0.471, y, z - 0.076);
                let q = v(s * 0.892, y * 0.57, z + 0.183);
                m.tube(p, q, 0.064, 0.046, 8, false, STEEL);
                m.rod(p.lerp(q, 0.28), p.lerp(q, 0.686), 0.067, 8, SILVER);
            }
        }
    }
    if !high {
        m.rod(
            v(0.382 * s, 0.263, 1.403),
            v(0.864 * s, 0.184, 1.629),
            0.068,
            5,
            AMBER,
        );
    } else {
        for (i, y) in [-0.194, 0.197].into_iter().enumerate() {
            let a = v(0.431 * s, y, -0.269);
            let b = v(0.93 * s, y * 0.82, 0.348);
            let c = v(0.431 * s, y, 0.913);
            for (p, q) in [(a, b), (b, c)] {
                m.tube(p, q, 0.051, 0.041, 8, false, FRAME);
                m.rod(p.lerp(q, 0.171), p.lerp(q, 0.49), 0.054, 8, CU);
                m.rod(p.lerp(q, 0.71), p.lerp(q, 0.88), 0.049, 8, SILVER);
            }
            let p = v(s * 0.601, y, 0.748);
            let q = v(s * 0.651, y, 0.157);
            m.tube(
                p,
                q,
                0.016,
                0.021,
                8,
                false,
                if i == 0 { STEEL } else { AMBER },
            );
        }
        // Aft cradle with an exposed hydraulic ram and paired coolant
        // return lines. Angle the tie over the rim of the service hatch.
        let root = v(0.382 * s, 0.263, 1.403);
        let pin = v(0.864 * s, 0.184, 1.629);
        m.rod(root, pin, 0.068, 8, STEEL);
        m.rod(root.lerp(pin, 0.17), root.lerp(pin, 0.51), 0.073, 8, AMBER);
        m.rod(root.lerp(pin, 0.46), root.lerp(pin, 0.56), 0.086, 8, FRAME);
        m.rod(root.lerp(pin, 0.55), root.lerp(pin, 0.89), 0.071, 8, SILVER);
        m.tube(
            v(0.363 * s, 0.147, 1.502),
            v(0.818 * s, 0.117, 1.202),
            0.042,
            0.059,
            8,
            false,
            CU,
        );
        for d in [0.0f32, 0.066] {
            let at = |x: f32, y: f32, z: f32| v(x * s, y - d, z + d * 0.58);
            pipe(
                m,
                &[
                    at(0.379, -0.098, 1.234),
                    at(0.409, -0.116, 1.447),
                    at(0.453, -0.097, 1.532),
                    at(0.51, -0.059, 1.579),
                    at(0.666, -0.011, 1.597),
                    at(0.714, 0.0, 1.578),
                    at(0.775, 0.033, 1.51),
                ],
                0.024,
                CU,
            );
            m.rod(
                at(0.539, -0.052, 1.582),
                at(0.587, -0.036, 1.588),
                0.031,
                8,
                STEEL,
            );
        }
        m.rod(
            v(0.58 * s, 0.181, -0.331),
            v(0.58 * s, 0.181, 1.041),
            0.029,
            8,
            STEEL,
        );
        m.cuboid(v(s * 0.58, 0.209, 0.344), v(0.019, 0.011, 0.855), ICE);
    }
}

// A continuous turned profile with one finish per shoulder. The last
// stations fold back into the nozzle, exposing the nested ion grids.
fn lathe(m: &mut Mesh, profile: &[(f32, f32, Finish)], n: usize) {
    for edge in profile.windows(2) {
        let (r, z, f) = edge[0];
        let (s, w, _) = edge[1];
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let (sin, cos) = (TAU * u).sin_cos();
            let d = v(cos, sin, 0.);
            let normal = (d * (w - z) - Z * (s - r)).norm();
            let k = m.vertex(d * r + Z * z, normal, [u, 0.], f);
            m.vertex(d * s + Z * w, normal, [u, 1.], f);
            if i > 0 {
                m.quad(k - 2, k, k + 1, k - 1);
            }
        }
    }
    for (i, sign) in [(0, -1.), (profile.len() - 1, 1.)] {
        let (r, z, f) = profile[i];
        let k = m.vertex(Z * z, Z * sign, [0.5, 0.5], f);
        for j in 0..n {
            let (s, c) = (j as f32 * sign * TAU / n as f32).sin_cos();
            m.vertex(v(c * r, s * r, z), Z * sign, [c, s], f);
            m.tri(k, k + 1 + j as u32, k + 1 + ((j + 1) % n) as u32);
        }
    }
}

fn drive(m: &mut Mesh, high: bool) {
    if !high {
        lathe(
            m,
            &[
                (0.291, -0.925, FRAME),
                (0.516, -0.51, TILE),
                (0.531, 0.33, AMBER),
                (0.524, 0.532, CU),
                (0.474, 0.691, FRAME),
                (0.477, 1.063, TILE),
                (0.549, 1.27, TILE),
                (0.544, 1.57, STEEL),
                (0.438, 1.806, FRAME),
                (0.474, 2.117, SILVER),
                (0.381, 2.149, FIELD),
                (0.329, 2.039, ION),
                (0.244, 2.018, FRAME),
                (0.134, 2.023, CORE),
            ],
            12,
        );
        m.rod(-Z * 0.918, -Z * 0.94, 0.112, 8, CU);
        m.torus(Z * 0.865, 0.472, 0.036, 10, 4, CU);
        m.block(
            v(0., 0.53, 1.351),
            v(0.129, 0.043, 0.283),
            Quat::IDENTITY,
            ICE,
        );
        stabiliser(m, false);
        return;
    }
    lathe(
        m,
        &[
            (0.229, -0.923, STEEL),
            (0.281, -0.899, INK),
            (0.295, -0.857, CU),
            (0.346, -0.773, STEEL),
            (0.456, -0.54, FRAME),
            (0.478, -0.39, FRAME),
            (0.475, 0.573, INK),
            (0.431, 0.727, FRAME),
            (0.443, 1.037, STEEL),
            (0.5, 1.208, FRAME),
            (0.511, 1.499, STEEL),
            (0.446, 1.703, INK),
            (0.395, 1.811, BRONZE),
            (0.426, 1.991, FRAME),
            (0.481, 2.089, SILVER),
            (0.476, 2.132, STEEL),
            (0.454, 2.15, INK),
            (0.406, 2.15, STEEL),
            (0.394, 2.137, FIELD),
            (0.385, 2.093, INK),
            (0.379, 2.066, STEEL),
            (0.349, 2.033, FIELD),
            (0.322, 1.992, ION),
            (0.283, 1.986, FIELD),
            (0.271, 2.015, INK),
            (0.232, 2.021, FIELD),
            (0.222, 2.021, ION),
            (0.176, 1.984, FIELD),
            (0.157, 1.967, STEEL),
            (0.143, 2.026, INK),
            (0.114, 2.034, ION),
            (0.093, 2.041, CORE),
        ],
        56,
    );
    // Armoured intake and ceramic split cowl. Deliberate axial
    // gaps expose the graphite casing and collector coils beneath.
    for i in 0..8 {
        let a = i as f32 * TAU / 8.;
        let angle = Quat::axis(Z, a);
        let point = |r, z| angle.rotate(v(r, 0., z));
        for (r, w, z, d, f) in [
            (0.416, 0.087, -0.625, 0.243, CLAY),
            (0.482, 0.08, -0.103, 0.731, TILE),
            (0.485, 0.08, 0.381, 0.206, AMBER),
            (0.484, 0.078, 0.558, 0.107, TILE),
            (
                0.509,
                0.086,
                1.351,
                0.426,
                if i == 0 { AMBER } else { TILE },
            ),
        ] {
            m.arc(r, w, z, d, a - 0.377, a + 0.377, 4, f);
        }
        // Lift eyes, exposed latches and a small set of registration marks.
        let tab = |r, y, z| angle.rotate(v(r, y, z));
        for sign in [-1., 1.] {
            m.block(
                tab(0.515, sign * 0.166, 0.222),
                v(0.034, 0.033, 0.128),
                angle,
                STEEL,
            );
            m.rod(
                tab(0.526, sign * 0.166, 0.241),
                tab(0.54, sign * 0.166, 0.241),
                0.012,
                6,
                SILVER,
            );
            m.block(
                tab(0.533, sign * 0.128, 1.247),
                v(0.032, 0.086, 0.019),
                angle,
                ORANGE,
            );
        }
        m.block(point(0.532, 0.384), v(0.018, 0.174, 0.046), angle, INK);
        for k in -1..=1 {
            m.block(
                tab(0.544, k as f32 * 0.052, 0.384),
                v(0.008, 0.029, 0.036),
                angle * Quat::axis(X, 0.46),
                TILE,
            );
        }
        m.block(point(0.531, -0.116), v(0.026, 0.238, 0.415), angle, CLAY);
        m.block(point(0.547, -0.104), v(0.016, 0.143, 0.342), angle, INK);
        for k in 0..5 {
            let p = point(0.563, -0.228 + k as f32 * 0.063);
            m.block(
                p,
                v(0.037, 0.135, 0.023),
                angle * Quat::axis(Y, 0.38),
                STEEL,
            );
        }
        m.block(point(0.554, 1.356), v(0.027, 0.105, 0.305), angle, FRAME);
        m.block(point(0.569, 1.367), v(0.01, 0.033, 0.22), angle, ICE);
        for j in [-1., 1.] {
            let p = angle.rotate(v(0.535, j * 0.12, 1.442));
            m.tube(p, p + angle.rotate(X) * 0.02, 0.024, 0.021, 6, true, STEEL);
        }
        m.block(point(0.514, 0.872), v(0.113, 0.097, 0.526), angle, FRAME);
        m.block(point(0.578, 0.873), v(0.027, 0.069, 0.317), angle, STEEL);
        m.block(point(0.595, 0.873), v(0.014, 0.036, 0.184), angle, ORANGE);
    }
    for j in 0..8 {
        m.torus(
            Z * (0.657 + j as f32 * 0.063),
            0.461,
            0.025,
            32,
            6,
            if j % 4 == 0 { BRONZE } else { CU },
        );
    }
    for (z, r, thick, f) in [
        (-0.531, 0.458, 0.024, SILVER),
        (0.282, 0.496, 0.022, FRAME),
        (1.14, 0.493, 0.027, SILVER),
        (1.593, 0.497, 0.028, CU),
        (1.686, 0.455, 0.021, SILVER),
        (1.811, 0.402, 0.022, CU),
        (2.046, 0.452, 0.016, CU),
    ] {
        m.torus(Z * z, r, thick, 32, 6, f);
    }
    // Straight heat-dump ribs run between the load rings. Each lip has
    // a locking tooth and a staggered pattern of studs and index lamps.
    for j in 0..24 {
        let a = j as f32 * TAU / 24.;
        let q = Quat::axis(Z, a);
        let point = |r, z| q.rotate(v(r, 0., z));
        m.block(
            point(0.435, 1.89),
            v(0.048, 0.066, 0.235),
            q * Quat::axis(Y, 0.102),
            if j % 3 == 0 { SILVER } else { STEEL },
        );
        if j % 3 != 0 {
            m.rod(point(0.434, 2.15), point(0.434, 2.156), 0.014, 6, SILVER);
        }
        m.block(
            point(0.423, 2.148),
            v(0.041, 0.045, 0.009),
            q,
            if j % 3 == 0 { ICE } else { STEEL },
        );
        if j % 3 == 0 {
            m.block(point(0.482, 2.069), v(0.039, 0.075, 0.109), q, BRONZE);
            m.block(point(0.507, 2.073), v(0.017, 0.041, 0.067), q, AMBER);
        }
        let p = point(0.301, 1.998);
        m.block(p, v(0.039, 0.012, 0.019), q, FIELD);
        m.block(
            point(0.369, 2.052),
            v(0.061, 0.012, 0.018),
            q * Quat::axis(Y, -0.69),
            INK,
        );
        m.block(
            point(0.262, -0.894),
            v(0.055, 0.027, 0.063),
            q * Quat::axis(Y, 0.29),
            FRAME,
        );
    }
    m.rod(-Z * 0.904, -Z * 0.94, 0.213, 24, FRAME);
    m.rod(-Z * 0.934, -Z * 0.946, 0.17, 24, INK);
    m.torus(-Z * 0.948, 0.158, 0.013, 24, 6, CU);
    m.rod(-Z * 0.939, -Z * 0.953, 0.101, 24, FIELD);
    m.rod(-Z * 0.951, -Z * 0.965, 0.072, 20, STEEL);
    m.rod(-Z * 0.963, -Z * 0.967, 0.032, 12, NAV);
    stabiliser(m, true);
}

// The swept roof coolers are canted outward. Their dark strips carry the
// heat exchanger behind the ivory protective leading edge.
fn stabiliser(m: &mut Mesh, high: bool) {
    let p = |x: f32, y: f32, z: f32| v(x + 0.37 * y, y, z);
    let at = |x| {
        [
            p(x, 0.348, 0.156),
            p(x, 0.905, 0.815),
            p(x, 0.961, 1.338),
            p(x, 0.863, 1.481),
            p(x, 0.374, 1.556),
        ]
    };
    let a = at(-0.048);
    let b = at(0.048);
    for j in 0..5 {
        let k = (j + 1) % 5;
        m.panel([a[j], a[k], b[k], b[j]], if j == 1 { AMBER } else { TILE });
    }
    for (mut path, s) in [(a, -1.), (b, 1.)] {
        if s < 0. {
            path.reverse();
        }
        let k = m.verts.len() as u32;
        for q in path {
            m.vertex(q, v(s, -0.37 * s, 0.).norm(), [q.z, q.y], TILE);
        }
        for j in 1..4 {
            m.tri(k, k + j, k + j + 1);
        }
    }
    if high {
        // Conductive cap and a grab point at the base of each radiator.
        m.rod(p(0., 0.539, 0.641), p(0., 0.918, 0.853), 0.024, 6, CLAY);
        for sign in [-1., 1.] {
            let x = 0.05 * sign;
            let mut plate = [
                p(x, 0.528, 0.502),
                p(x, 0.842, 0.898),
                p(x, 0.88, 1.322),
                p(x, 0.527, 1.43),
            ];
            if sign < 0. {
                plate.reverse();
            }
            m.panel(plate, FRAME);
            for j in 0..7 {
                let y = 0.562 + j as f32 * 0.041;
                let x = 0.054 * sign;
                m.tube(
                    p(x, y, 0.58 + j as f32 * 0.055),
                    p(x, y, 1.383 - j as f32 * 0.011),
                    0.011,
                    0.011,
                    4,
                    false,
                    if j % 2 == 0 { STEEL } else { CU },
                );
            }
            m.rod(
                p(0.054 * sign, 0.88, 0.908),
                p(0.054 * sign, 0.921, 1.32),
                0.012,
                5,
                ICE,
            );
        }
        m.rod(p(0., 0.927, 1.288), p(0., 0.921, 1.366), 0.056, 8, FRAME);
        m.rod(p(0., 0.927, 1.36), p(0., 0.921, 1.391), 0.036, 8, NAV);
    }
}
