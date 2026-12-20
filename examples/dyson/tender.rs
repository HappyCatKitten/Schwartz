//! A short-range orbital service tender. The drive bells face +Z.
//! Both meshes share the same frame and mounting points.
use schwartz::{
    math::*,
    mesh::{Finish, Mesh},
};

// Off-white thermal ceramic over a manganese-steel chassis. Mark the
// removable hot-end shields and folding gear with safety orange.
const TILE: Finish = Finish(v(0.837, 0.806, 0.713), 1.);
const CLAY: Finish = Finish(v(0.423, 0.427, 0.402), 1.);
const AMBER: Finish = Finish(v(0.91, 0.478, 0.102), 13.);
const ORANGE: Finish = Finish(v(0.93, 0.289, 0.066), 13.);
const FRAME: Finish = Finish(v(0.145, 0.159, 0.174), 13.);
const INK: Finish = Finish(v(0.073, 0.078, 0.082), 5.);
const STEEL: Finish = Finish(v(0.388, 0.395, 0.405), 2.);
const SILVER: Finish = Finish(v(0.743, 0.733, 0.709), 11.);
const CU: Finish = Finish(v(0.715, 0.489, 0.327), 10.);
const BRONZE: Finish = Finish(v(0.399, 0.283, 0.198), 10.);
const WINDOW: Finish = Finish(v(0.035, 0.054, 0.064), 15.);
const NAV: Finish = Finish(v(1., 0.448, 0.159), 3.);
const ICE: Finish = Finish(v(0.574, 0.693, 0.795), 3.);
const FIELD: Finish = Finish(v(0.083, 0.161, 0.269), 3.);
const ION: Finish = Finish(v(0.393, 0.706, 1.), 3.);
const CORE: Finish = Finish(v(0.91, 0.971, 1.), 3.);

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
        radiator(&mut m, high);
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
    if high {
        super::occlusion::bake(&mut m, 0.047);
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
    // Two projecting docking forks keep tether catches clear of the glass.
    // The port fork houses a forward ranging probe.
    for sign in [-1., 1.] {
        let at = |x: f32, y, z| v(sign * x, y, z);
        let point = at(0.35, -0.287, -2.576);
        let root = at(0.414, -0.262, -1.918);
        m.tube(root, point, 0.076, 0.038, 6, true, STEEL);
        m.tube(
            root.lerp(point, 0.132),
            root.lerp(point, 0.672),
            0.081,
            0.066,
            6,
            true,
            CLAY,
        );
        if high {
            let end = root.lerp(point, 0.816);
            let throat = at(0.302, -0.116, -1.986);
            m.rod(throat, end, 0.016, 6, SILVER);
            m.rod(
                throat.lerp(end, 0.291),
                throat.lerp(end, 0.563),
                0.026,
                6,
                BRONZE,
            );
            case(m, point, v(0.108, 0.109, 0.121), FRAME);
            m.rod(point - Z * 0.058, point - Z * 0.074, 0.029, 8, ICE);
            if sign < 0. {
                let base = point + v(-0.034, 0.004, -0.056);
                m.tube(base, base - Z * 0.447, 0.015, 0.004, 6, true, SILVER);
                m.rod(base, base - Z * 0.091, 0.017, 6, CU);
            }
        }
    }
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
    let aerial = v(-0.02, 0.847, -0.415);
    m.tube(
        aerial,
        aerial + v(0.084, 0.569, 0.178),
        0.027,
        0.009,
        6,
        true,
        STEEL,
    );
    m.rod(
        aerial + v(0.046, 0.312, 0.096),
        aerial + v(0.064, 0.436, 0.136),
        0.022,
        6,
        TILE,
    );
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
    m.cuboid(v(0., 0.192, 1.694), v(0.154, 0.011, 0.007), ICE);
    // Vessel 07. Cut each stencil into planar strokes over one sliding
    // door so that the parting line always falls between the digits.
    for sign in [-1., 1.] {
        let x = 0.122 * sign;
        case(m, v(x, 0., 1.697), v(0.233, 0.303, 0.029), TILE);
        let ink = |dx, y| v(x + dx, y, 1.715);
        let stroke = |m: &mut Mesh, x0, x1, y0, y1| {
            m.panel([ink(x0, y0), ink(x1, y0), ink(x1, y1), ink(x0, y1)], INK);
        };
        stroke(m, -0.071, 0.071, 0.067, 0.104);
        if sign < 0. {
            stroke(m, -0.071, -0.029, -0.065, 0.067);
            stroke(m, 0.029, 0.071, -0.065, 0.067);
            stroke(m, -0.071, 0.071, -0.102, -0.065);
        } else {
            m.panel(
                [
                    ink(-0.049, -0.102),
                    ink(-0.004, -0.102),
                    ink(0.071, 0.067),
                    ink(0.026, 0.067),
                ],
                INK,
            );
        }
        for y in [-0.105, 0.105] {
            let p = v(0.217 * sign, y, 1.71);
            m.rod(p, p + Z * 0.008, 0.009, 6, STEEL);
        }
    }
    m.cuboid(v(0., -0.218, 1.678), v(0.425, 0.058, 0.014), FRAME);
    for j in -2..=2 {
        m.block(
            v(j as f32 * 0.073, -0.218, 1.687),
            v(0.035, 0.044, 0.009),
            Quat::axis(Z, -0.39),
            AMBER,
        );
    }
    for s in [-1., 1.] {
        case(m, v(0.356 * s, 0.409, 1.14), v(0.163, 0.151, 0.37), AMBER);
        case(m, v(0.355 * s, 0.406, 1.315), v(0.145, 0.118, 0.049), INK);
        case(m, v(0.355 * s, 0.406, 1.341), v(0.031, 0.021, 0.011), NAV);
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
    m.cuboid(v(-0.208, 0.846, -0.311), v(0.094, 0.018, 0.016), ICE);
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
        m.cuboid(v(s * 0.58, 0.209, 0.344), v(0.019, 0.011, 0.855), SILVER);
    }
}

// A continuous turned profile with one finish per shoulder. The last
// stations fold back into the nozzle, exposing the nested ion grids.
fn lathe(m: &mut Mesh, profile: &[(f32, f32, Finish)], n: usize) {
    for edge in profile.windows(2) {
        let (r, z, f) = edge[0];
        let (s, w, inner) = edge[1];
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let (sin, cos) = (TAU * u).sin_cos();
            let d = v(cos, sin, 0.);
            let normal = (d * (w - z) - Z * (s - r)).norm();
            let k = m.vertex(d * r + Z * z, normal, [u, 0.], f);
            // The arc fades out continuously into the blue plasma sheath.
            let next = if f.1 == 3. && inner.1 == 3. { inner } else { f };
            m.vertex(d * s + Z * w, normal, [u, 1.], next);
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
                (0.376, 2.149, INK),
                (0.317, 2.009, FIELD),
                (0.27, 1.977, ION),
                (0.206, 1.952, CORE),
            ],
            12,
        );
        m.rod(-Z * 0.918, -Z * 0.94, 0.112, 8, CU);
        m.torus(Z * 0.865, 0.472, 0.036, 10, 4, CU);
        m.block(
            v(0., 0.53, 1.351),
            v(0.074, 0.031, 0.128),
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
            (0.388, 2.132, INK),
            (0.369, 2.092, BRONZE),
            (0.336, 2.028, INK),
            (0.319, 2.012, FIELD),
            (0.297, 1.977, ION),
            (0.263, 1.953, Finish(v(0.621, 0.824, 1.), 3.)),
            (0.218, 1.941, CORE),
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
        m.block(
            point(0.569, 1.367),
            v(0.01, 0.021, 0.118),
            angle,
            if i == 0 { ICE } else { SILVER },
        );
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
    // External control looms and clips follow the canted engine shoulder.
    // These run over the turbine jacket between the modular service hatches.
    let loom = Quat::axis(Z, 0.406);
    let at = |x, y, z| loom.rotate(v(x, y, z));
    for (y, r, f) in [(-0.048, 0.013, CU), (0., 0.018, STEEL), (0.047, 0.012, INK)] {
        pipe(
            m,
            &[
                at(0.494, y, -0.379),
                at(0.558, y, -0.315),
                at(0.572, y, -0.194),
                at(0.572, y, 0.158),
                at(0.547, y, 0.417),
                at(0.551, y, 0.578),
                at(0.574, y, 0.718),
                at(0.574, y, 1.083),
                at(0.581, y, 1.218),
                at(0.526, y, 1.276),
            ],
            r,
            f,
        );
    }
    for z in [-0.202, 0.152, 0.701, 1.067] {
        m.block(at(0.544, 0., z), v(0.114, 0.146, 0.031), loom, FRAME);
        m.block(at(0.602, 0., z), v(0.014, 0.092, 0.024), loom, SILVER);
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
            if j % 3 == 0 { CU } else { STEEL },
        );
        if j % 3 == 0 {
            m.block(point(0.482, 2.069), v(0.039, 0.075, 0.109), q, BRONZE);
            m.block(point(0.507, 2.073), v(0.017, 0.041, 0.067), q, AMBER);
        }
        // A segmented refractory liner. Each petal shadows its
        // neighbour at the mouth, stopping short of the hot core.
        let skew = if j % 2 == 0 { 0.003 } else { -0.003 };
        m.block(
            point(0.345 + skew, 2.068),
            v(0.024, 0.084, 0.157),
            q * Quat::axis(Y, 0.463),
            match j % 5 {
                0 => TILE,
                3 => BRONZE,
                _ => STEEL,
            },
        );
        m.block(
            point(0.366 + skew, 2.117),
            v(0.024, 0.015, 0.068),
            q * Quat::axis(Y, 0.463),
            INK,
        );
        let lock = q.rotate(v(0.464, 0., 1.933));
        m.block(
            lock,
            v(0.025, 0.042, 0.131),
            q,
            if j % 2 == 0 { FRAME } else { BRONZE },
        );
        m.block(
            lock + q.rotate(X) * 0.014,
            v(0.009, 0.022, 0.071),
            q,
            SILVER,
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
    nozzle_shields(m);
    stabiliser(m, true);
}

// Eight removable nozzle petals over the thermal liner. The cutbacks
// expose the thrust ring, ram and locking jaw between adjacent shields.
fn nozzle_shields(m: &mut Mesh) {
    for k in 0..8 {
        let q = Quat::axis(Z, (k as f32 + 0.5) * TAU / 8.);
        let at = |r, y, z| q.rotate(v(r, y, z));
        let start = m.verts.len();
        // Width runs tangentially in this frame, depth radially. The
        // narrow outboard corner keeps clearance at the aft cradle.
        shell(
            m,
            ZERO,
            &[
                [1.681, 0.107, 0.45, 0.526, 0.022],
                [1.736, 0.15, 0.454, 0.582, 0.039],
                [1.937, 0.137, 0.478, 0.557, 0.027],
                [2.043, 0.103, 0.481, 0.524, 0.015],
            ],
            if k % 4 == 2 { ORANGE } else { TILE },
        );
        // (tangent, radius, axis) is right-handed with tangent along -Y.
        for vertex in &mut m.verts[start..] {
            let rotate = |v: V3| at(v.y, -v.x, v.z);
            vertex.p = rotate(vertex.p);
            vertex.n = rotate(vertex.n);
        }
        let lock = Quat::axis(Y, -0.126);
        m.block(at(0.571, 0., 1.836), v(0.013, 0.098, 0.147), q * lock, INK);
        m.block(
            at(0.579, 0., 1.821),
            v(0.011, 0.047, 0.084),
            q * lock,
            STEEL,
        );
        m.block(
            at(0.547, 0., 1.979),
            v(0.013, 0.187, 0.044),
            q * Quat::axis(Y, -0.305),
            FRAME,
        );
        let hinge = Quat::axis(Z, k as f32 * TAU / 8.);
        let p = |r, z| hinge.rotate(v(r, 0., z));
        let piston = p(0.558, 1.72);
        let jaw = p(0.511, 2.033);
        m.block(p(0.499, 1.725), v(0.182, 0.082, 0.079), hinge, BRONZE);
        m.tube(
            piston,
            piston.lerp(jaw, 0.51),
            0.043,
            0.036,
            8,
            false,
            FRAME,
        );
        m.rod(piston.lerp(jaw, 0.48), jaw, 0.022, 8, SILVER);
        m.block(jaw, v(0.074, 0.071, 0.064), hinge, CU);
    }
}

// The ridge follows the wake. Canted outward, these fold-up radiators keep
// their cooling faces clear of the plume and the centreline telemetry mast.
fn stabiliser(m: &mut Mesh, high: bool) {
    let p = |x: f32, y: f32, z: f32| v(x + 0.532 * y - 0.057, y, z);
    // The thin upper blade trails a thicker, armoured pivot. The visible
    // rear spar is a separate orange heat shield.
    let taper = |y| 0.112 - 0.058 * (y - 0.339);
    let section = |s: f32| {
        [
            p(s * taper(0.339), 0.339, 0.044),
            p(s * taper(1.311), 1.311, 1.17),
            p(s * taper(1.413), 1.413, 1.593),
            p(s * taper(1.307), 1.307, 1.721),
            p(s * taper(0.339), 0.339, 1.517),
        ]
    };
    let a = section(-1.);
    let b = section(1.);
    for j in 0..5 {
        let k = (j + 1) % 5;
        let f = [TILE, ORANGE, ORANGE, FRAME, INK][j];
        m.panel([a[j], a[k], b[k], b[j]], f);
    }
    for (mut path, sign) in [(a, -1.), (b, 1.)] {
        if sign < 0. {
            path.reverse();
        }
        let k = m.verts.len() as u32;
        for q in path {
            m.vertex(
                q,
                v(sign, 0.058 - 0.532 * sign, 0.).norm(),
                [q.z, q.y],
                TILE,
            );
        }
        for j in 1..4 {
            m.tri(k, k + j, k + j + 1);
        }
        // The taper below is shared by the heat exchanger and its ceramic border.
        let face = |y: f32, z, offset| p(sign * (taper(y) + offset), y, z);
        let mut vent = [
            face(0.543, 0.463, 0.009),
            face(1.122, 1.182, 0.009),
            face(1.122, 1.467, 0.009),
            face(0.543, 1.37, 0.009),
        ];
        if sign < 0. {
            vent.reverse();
        }
        m.panel(vent, INK);
        if high {
            // Angled copper vanes are backed by a dark heat sink.
            for j in 0..9 {
                let t = (j as f32 + 0.5) / 9.;
                let y = 0.543 + 0.579 * t;
                m.tube(
                    face(y, 0.505 + t * 0.718, 0.026),
                    face(y, 1.337 + t * 0.097, 0.026),
                    0.017,
                    0.017,
                    5,
                    false,
                    if j % 4 == 0 { CU } else { STEEL },
                );
            }
            let mut flash = [
                face(1.176, 1.091, 0.008),
                face(1.29, 1.216, 0.008),
                face(1.29, 1.63, 0.008),
                face(1.176, 1.603, 0.008),
            ];
            if sign < 0. {
                flash.reverse();
            }
            m.panel(flash, ORANGE);
        }
    }
    let lower = p(0., 0.56, 1.573);
    let upper = p(0., 1.303, 1.73);
    m.tube(lower, upper, 0.076, 0.048, 6, true, ORANGE);
    if high {
        for t in [0.18, 0.27, 0.83] {
            m.rod(
                lower.lerp(upper, t),
                lower.lerp(upper, t + 0.052),
                0.076,
                8,
                FRAME,
            );
        }
        m.rod(p(0., 1.353, 1.605), p(0., 1.353, 1.727), 0.067, 8, FRAME);
        m.rod(p(0., 1.353, 1.727), p(0., 1.353, 1.753), 0.041, 8, NAV);
    }
}

// Fold-out cooler with a separate cold-gas steering pod. The complete
// truss hinges on two collars clear of the main engine's split cowl.
fn radiator(m: &mut Mesh, high: bool) {
    let q = Quat::axis(Z, -0.54);
    let at = |r, y, z| v(0.453, -0.128, 0.) + q.rotate(v(r, y, z));
    for z in [0.07, 1.343] {
        m.block(at(0.148, 0., z), v(0.355, 0.165, 0.128), q, STEEL);
        m.block(at(0.603, 0., z), v(0.739, 0.071, 0.063), q, TILE);
        if high {
            let pin = at(0.265, 0., z);
            m.rod(pin - Z * 0.112, pin + Z * 0.112, 0.087, 10, FRAME);
            m.rod(pin - Z * 0.041, pin + Z * 0.041, 0.093, 10, CU);
            for s in [-1., 1.] {
                m.rod(
                    pin + Z * (s * 0.109),
                    pin + Z * (s * 0.127),
                    0.05,
                    8,
                    SILVER,
                );
                m.block(at(0.586, s * 0.031, z), v(0.483, 0.019, 0.081), q, FRAME);
            }
        }
    }
    m.block(at(0.211, 0., 0.706), v(0.051, 0.087, 1.279), q, BRONZE);
    m.block(at(0.896, 0., 0.717), v(0.044, 0.068, 1.285), q, STEEL);
    if high {
        // Three independent shutter banks protect the heat pump. Broad
        // tie bars distribute loads along the root and tip of each bank.
        for (z, depth, f) in [
            (0.136, 0.067, TILE),
            (0.52, 0.047, STEEL),
            (0.87, 0.047, STEEL),
            (1.256, 0.094, TILE),
        ] {
            m.block(at(0.553, 0., z), v(0.66, 0.095, depth), q, f);
            if z > 1. {
                m.block(at(0.552, 0.051, z), v(0.298, 0.008, 0.053), q, ORANGE);
            }
        }
        for j in 0..15 {
            let z = 0.205 + (j / 5) as f32 * 0.349 + (j % 5) as f32 * 0.058;
            m.block(
                at(0.553, 0., z),
                v(0.661, 0.041, 0.046),
                q * Quat::axis(X, 0.65),
                if j % 5 == 0 { BRONZE } else { FRAME },
            );
            // Narrow conductive leading edges catch the incident key.
            m.block(at(0.556, 0.032, z), v(0.662, 0.008, 0.012), q, STEEL);
        }
        for r in [0.316, 0.564, 0.795] {
            m.block(
                at(r, 0., 0.698),
                v(0.027, 0.106, 1.267),
                q,
                if r > 0.7 { ORANGE } else { CLAY },
            );
        }
        for (y, r, f) in [(0.081, 0.022, CU), (-0.063, 0.017, STEEL)] {
            pipe(
                m,
                &[
                    at(0.059, y * 2., 0.082),
                    at(0.141, y, 0.084),
                    at(0.204, y, 0.176),
                    at(0.204, y, 1.225),
                    at(0.113, y, 1.32),
                    at(0.013, y * 2., 1.32),
                ],
                r,
                f,
            );
        }
        for z in [0.275, 0.613, 1.081] {
            m.block(at(0.205, 0., z), v(0.065, 0.202, 0.029), q, FRAME);
        }
    } else {
        m.block(at(0.558, 0., 0.691), v(0.662, 0.066, 1.221), q, INK);
    }

    // Recessed verniers on both ends keep the burn axis clear of the cooler.
    let center = at(1.026, 0., 0.);
    shell(
        m,
        center,
        &[
            [-0.436, 0.036, -0.035, 0.034, 0.019],
            [0.055, 0.104, -0.116, 0.124, 0.065],
            [0.386, 0.117, -0.164, 0.138, 0.062],
            [1.341, 0.115, -0.143, 0.128, 0.049],
            [1.702, 0.068, -0.096, 0.093, 0.037],
        ],
        CLAY,
    );
    for side in [-1., 1.] {
        let p = center + v(0., 0.041 * side, 1.726);
        m.tube(p, p + Z * 0.114, 0.027, 0.039, 8, true, FRAME);
        m.rod(
            p + Z * 0.112,
            p + Z * 0.119,
            0.025,
            8,
            if side > 0. { ICE } else { INK },
        );
    }
    if high {
        case(
            m,
            center + v(0., 0.123, 0.778),
            v(0.154, 0.077, 0.687),
            TILE,
        );
        case(
            m,
            center + v(0.111, 0., 0.773),
            v(0.034, 0.166, 0.901),
            FRAME,
        );
        for j in 0..6 {
            m.block(
                center + v(0.128, 0.006, 0.394 + j as f32 * 0.086),
                v(0.04, 0.119, 0.05),
                Quat::axis(Y, -0.327),
                STEEL,
            );
        }
        for z in [0.109, 0.329, 1.163, 1.328] {
            case(
                m,
                center + Z * z,
                v(0.26, 0.332, 0.041),
                if z < 0.2 { AMBER } else { STEEL },
            );
        }
        m.cuboid(center + v(0., 0.167, 0.785), v(0.107, 0.016, 0.557), FRAME);
        m.cuboid(center + v(0., 0.178, 0.61), v(0.057, 0.015, 0.082), NAV);
        let tip = center + v(0., 0., -0.408);
        m.tube(tip, tip - Z * 0.439, 0.016, 0.005, 6, true, SILVER);
        m.rod(tip, tip - Z * 0.091, 0.029, 8, FRAME);
        // A weighted, sprung landing foot folds against the steering pod.
        // Leave an open triangle between the hydraulic ram and trailing strut.
        let foot = center + v(0., -0.24, 1.51);
        let gear = center + v(0., -0.157, 1.165);
        m.tube(gear, gear.lerp(foot, 0.53), 0.048, 0.042, 8, true, FRAME);
        m.tube(gear.lerp(foot, 0.53), foot, 0.025, 0.022, 8, false, SILVER);
        m.rod(
            gear.lerp(foot, 0.32),
            gear.lerp(foot, 0.43),
            0.048,
            8,
            ORANGE,
        );
        m.tube(
            center + v(0., -0.133, 1.563),
            foot,
            0.033,
            0.024,
            6,
            false,
            BRONZE,
        );
        m.rod(foot - X * 0.057, foot + X * 0.057, 0.037, 8, STEEL);
        case(m, foot - Y * 0.046, v(0.152, 0.048, 0.312), FRAME);
        case(m, foot - Y * 0.073, v(0.141, 0.018, 0.286), INK);
        // An exchangeable outer fairing protects the cold-gas plumbing.
        shell(
            m,
            center,
            &[
                [1.357, 0.116, -0.146, 0.134, 0.053],
                [1.386, 0.129, -0.155, 0.143, 0.057],
                [1.514, 0.118, -0.136, 0.129, 0.048],
                [1.542, 0.105, -0.131, 0.114, 0.042],
            ],
            ORANGE,
        );
        shell(
            m,
            center,
            &[
                [1.553, 0.103, -0.122, 0.119, 0.041],
                [1.588, 0.106, -0.123, 0.12, 0.043],
                [1.698, 0.082, -0.107, 0.108, 0.035],
                [1.715, 0.069, -0.101, 0.099, 0.035],
            ],
            TILE,
        );
        case(m, center + Z * 1.718, v(0.091, 0.173, 0.017), INK);
        // Diagonal warning marks on the clamshell sit on a sloped face.
        for i in 0..3 {
            let at = |x, y| {
                let z = 1.414 + i as f32 * 0.032 + x + y * 0.142;
                center + v(0.131 - (z - 1.386) * 0.086, y, z)
            };
            m.panel(
                [
                    at(0., -0.065),
                    at(0., 0.062),
                    at(0.016, 0.062),
                    at(0.016, -0.065),
                ],
                FRAME,
            );
        }
    }
}

#[test]
fn both_tender_meshes_fit_the_flight_rig() {
    // film.js places both plume origins at the centre of the bell lips.
    // Keep an open throat there and respect the wingtip clearance.
    for detail in 0..=1 {
        let m = tender(detail);
        assert!(m.verts.iter().all(|v| v.p.x.abs() < 2.62));
        for s in [-1., 1.] {
            let origin = v(s * 1.12, -0.074, 2.15);
            let throat = m
                .verts
                .iter()
                .map(|v| v.p - origin)
                .filter(|p| p.z >= -0.005)
                .map(|p| p.x.hypot(p.y))
                .fold(f32::INFINITY, f32::min);
            assert!((0.35..0.42).contains(&throat), "bell radius {throat}");
        }
    }
}
