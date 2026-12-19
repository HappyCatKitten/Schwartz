//! The tide line and the route are fixed. Vary only the lots and ornament
//! with a deterministic hash so cell-local IDs stay stable across builds.
use super::*;

pub const VIEWS: [(V3, V3, f32); 5] = [
    (v(26., 13., 163.), v(-14., 41., -16.), 50.),
    (v(7., 5.75, 88.), v(-6., 15., -37.), 56.),
    (v(26., 4.18, 84.), v(29., 7.52, 25.), 57.),
    (v(-11., 18., 52.), v(16., 13., 31.), 49.),
    (v(103., 118., 152.), v(-59., 25., -56.), 45.),
];

fn weather(s: &mut Scene) {
    s.camera = Camera::new(VIEWS[0].0, VIEWS[0].1, VIEWS[0].2);
    for (field, val) in [
        (field::FLY, 1.),
        (field::WATER_ON, 1.),
        (field::WATER, 0.),
        (field::WATER_RED, 0.044),
        (field::WATER_GREEN, 0.376),
        (field::WATER_BLUE, 0.39),
        (field::WAVES, 0.48),
        (field::WIND, 0.52),
        (field::SUN_AZ, -113.),
        (field::SUN_EL, 19.),
        (field::SUN_POWER, 8.35),
        (field::SUN_WARMTH, 1.),
        (field::SKY, 0.36),
        (field::CLOUDS, 0.93),
        (field::FOG, 0.0033),
        (field::FOG_HEIGHT, 84.),
        (field::HAZE, 0.68),
        (field::MIST, 0.06),
        (field::SHAFTS, 0.21),
        (field::AMBIENT, 0.61),
        (field::BOUNCE, 0.59),
        (field::AO, 1.3),
        (field::EXPOSURE, -0.39),
        (field::BLOOM, 0.27),
        (field::CONTRAST, 1.17),
        (field::SATURATION, 1.15),
        (field::VIGNETTE, 0.23),
        (field::SHARPEN, 0.55),
    ] {
        s.settings[field] = val;
    }
}

fn choose(x: i32, z: i32, k: i32, seed: u32) -> usize {
    let on_canal = x.abs() == 1;
    match (x, z, k) {
        (-1, 0, 1) => return towers::WATCH,
        (1, 1, 2) => return towers::PALACE,
        (-1, 1, 1) => return 1,
        (-1, 1, 3) => return 5,
        (-1, 0, 3) => return 8,
        (-1, 0, 2) => return 7,
        (-1, 0, 0) => return 4,
        (1, 0, 0) => return 6,
        (1, 0, 2) => return 14,
        (1, -1, 0) => return 11,
        (1, 1, 0) => return 2,
        (2, 1, 0) => return 9,
        (_, 1, _) if on_canal => return 3,
        (_, 1, _) => return (seed % 6 + 1) as usize,
        _ => {}
    }
    let ring = (x.abs() + ((z + 4) % 8).abs()).min(12);
    let options = [
        2, 2, 3, 7, 5, 4, 0, 6, 1, 8, 7, 14, 9, 10, 5, 15, 16, 3, 17, 5,
    ];
    if ring >= 10 {
        return options[seed as usize % 9];
    }
    if on_canal && z % 3 != 0 && (k == 0 || k == 3) {
        return (seed % 6 + 1) as usize;
    }
    options[seed as usize % options.len()]
}

pub fn build() -> Result<(Level, Vec<Cell>), String> {
    let mut level = Level::new(VOID, 0);
    weather(&mut level.scene);
    let blocks = towers::Towers::new(&mut level)?;
    let roads = street::Street::new(&mut level)?;
    let docks = harbor::Harbor::new(&mut level)?;
    let sidewalk = boulevard::Boulevard::new(&mut level)?;
    let mut cells = Vec::new();
    for z in -19_i32..=4 {
        for x in -13_i32..=13 {
            let outer_limit = 13 - ((z + 8).abs() - 8).max(0);
            let edge = if x.abs() <= 3 {
                1
            } else {
                1 + ((x * x + 15 * x).div_euclid(5)).rem_euclid(4)
            };
            if z > edge || x.abs() > outer_limit {
                continue;
            }
            let mut cell = Cell::new(x, z);
            let p = v(x as f32 * PITCH, DECK, z as f32 * PITCH);
            let rail = z % 4 == 0;
            if rail && x == 0 {
                roads.train(&mut cell, p + Z * 32.)?;
            }
            if x == 0 {
                docks.place(&mut cell, p, rail, &sidewalk)?;
            } else {
                let lot = |k| {
                    p + X * (if k % 2 == 0 { -14. } else { 14. })
                        + Z * (if k < 2 { -14. } else { 14. })
                };
                if (x, z) == (-1, 0) {
                    docks.civic(&mut cell, lot(1), towers::WATCH)?;
                }
                if (x, z) == (1, 1) {
                    docks.civic(&mut cell, lot(2), towers::PALACE)?;
                }
                roads.place(&mut cell, p, rail)?;
                sidewalk.block(&mut cell, p)?;
                for k in 0..4 {
                    let key = rand(x, z, 0x76504 + k as u32 * 7);
                    let kind = choose(x, z, k, key);
                    blocks.place(&mut cell, lot(k), kind, key)?;
                }
            }
            cells.push(cell);
        }
    }
    Ok((level, cells))
}
