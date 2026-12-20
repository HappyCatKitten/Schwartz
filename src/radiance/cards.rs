//! Offline surface-card capture of static level surfaces. The field stores
//! unsigned distances to occupied cell centres, so open meshes are valid.
//! Each occupied cell owns one or optionally two projected 2×2 material tiles.
use super::{atlas, grid::Finish};
use crate::{level::Level, math::*};
mod coverage;
pub use coverage::{cook_coverage, CaptureView, CoverageStats};
mod distance;
mod layers;
mod raster;
mod scene;
#[cfg(test)]
mod tests;

const MAX_CARDS: usize = 524_288;
const FIELD_WIDTH: usize = 2048;
const COLUMNS: usize = 512;

/// A stationary, axis-aligned capture box. Defaults cover Lower Sector.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// World-space centre in metres.
    pub center: V3,
    /// Length of one cell edge in metres, from 0.01 to 256.
    pub pitch: f32,
    /// Cell counts in X, Y, Z order, each from 1 to 256.
    pub dims: [usize; 3],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            center: v(-4., 6.75, 7.),
            pitch: 0.375,
            dims: [160, 80, 160],
        }
    }
}

impl Config {
    fn origin(self) -> V3 {
        self.center - V3::from(&self.dims.map(|n| n as f32)) * (0.5 * self.pitch)
    }
}

/// Rasterize visible static triangles and return the complete little-endian
/// SCCARDS1 file. Supply the same radiance material table as [super::Field::configure]
/// or an empty slice for levels without imported surface styles.
/// See docs/card_cook.md for the image layout and limits.
pub fn cook(level: &Level, maps: &[u8], config: Config) -> Result<Vec<u8>, &'static str> {
    cook_layered(level, maps, config, false, 0)
}

/// As [cook], preserving the RGB bytes and using the optional emission
/// residual in alpha. Legacy engines ignore the additional precision.
pub fn cook_precise_emission(
    level: &Level,
    maps: &[u8],
    config: Config,
) -> Result<Vec<u8>, &'static str> {
    cook_layered(level, maps, config, true, 0)
}

/// Retain up to `secondary_cards` additional projections across the volume.
/// A positive count is capped by the remaining atlas capacity. A capture
/// using extra projections is SCCARDS2 and requires the layered_cards renderer.
pub fn cook_layered(
    level: &Level,
    maps: &[u8],
    config: Config,
    precise_emission: bool,
    secondary_cards: usize,
) -> Result<Vec<u8>, &'static str> {
    Ok(capture(level, maps, config, secondary_cards, None)?.encode(precise_emission))
}

fn capture(
    level: &Level,
    maps: &[u8],
    config: Config,
    secondary_cards: usize,
    projection: Option<coverage::Plan>,
) -> Result<Capture, &'static str> {
    if secondary_cards > 131_072 {
        return Err("Secondary surface card budget exceeds 131072");
    }
    if !config.center.finite()
        || config.center.abs().max_component() > 1e6
        || !(0.01..=256.).contains(&config.pitch)
        || !config.dims.iter().all(|n| (1..=256).contains(n))
    {
        return Err("Invalid surface card volume");
    }
    let materials = atlas::Maps::parse(maps)?;
    let mut capture = Capture {
        config,
        projection,
        secondary_cards,
        ids: vec![0; config.dims.iter().product()],
        cells: Vec::new(),
        tiles: Vec::new(),
    };
    capture.scene(level, &materials)?;
    if capture.cells.is_empty() {
        return Err("No static surfaces in this volume, check the centre and pitch");
    }
    Ok(capture)
}

// Dense 1-based cell IDs, sparse candidate tiles. At a corner, keep
// separate projections until all contributing triangles are known.
struct Capture {
    projection: Option<coverage::Plan>,
    config: Config,
    secondary_cards: usize,
    ids: Vec<u32>,
    cells: Vec<[u32; 3]>,
    tiles: Vec<Tile>,
}

#[derive(Default)]
struct Tile {
    samples: [Sample; 4],
    parallel: Option<Box<[Sample; 4]>>,
    // Created only when opposite faces actually share a projection.
    sides: Option<Box<[Tile; 2]>>,
    // Thin luminous strips often miss all four centres of a card on a
    // larger opaque panel. Keep an extra layer per side only at emitters.
    lights: Option<Box<[[Sample; 2]; 4]>>,
}

#[derive(Default, Clone, Copy)]
struct Sample {
    material: Finish,
    surface: u32,
    normal: V3,
    area: f32,
    depth: f32,
    // Surface plane at the projected texel centre, before clipping.
    layer: f32,
    centered: bool,
}

impl Capture {
    fn tile(&mut self, [x, y, z]: [usize; 3], k: usize) -> Result<&mut Tile, &'static str> {
        let [nx, _, nz] = self.config.dims;
        let id = &mut self.ids[x + nx * (z + nz * y)];
        if *id == 0 {
            if self.cells.len() == MAX_CARDS {
                return Err(
                    "Over 524288 occupied cells, reduce the capture volume or increase pitch",
                );
            }
            self.cells.push([0; 3]);
            *id = self.cells.len() as u32;
        }
        let tile = &mut self.cells[*id as usize - 1][k];
        if *tile == 0 {
            self.tiles.push(Tile::default());
            *tile = self.tiles.len() as u32;
        }
        Ok(&mut self.tiles[*tile as usize - 1])
    }

    fn dominant(&self, cell: [u32; 3]) -> (usize, [Sample; 4]) {
        // Prefer coverage, with a bounded bonus to preserve small emitters
        // sharing the voxel with a larger piece of their housing.
        let mut best = 0.;
        let mut result = (0, [Sample::default(); 4]);
        for (axis, tile) in cell.into_iter().enumerate() {
            if tile == 0 {
                continue;
            }
            let samples = self.tiles[tile as usize - 1].visible(axis);
            let mut score = 0.;
            for s in &samples {
                score += s.area.min(1.) * (1. + s.material.emission.max_component().min(1.));
            }
            if score > best {
                best = score;
                result = (axis, samples);
            }
        }
        result
    }

    fn encode(self, precise_emission: bool) -> Vec<u8> {
        let (choices, extras) = self.choose_layers();
        self.write(precise_emission, choices, extras)
    }
    fn write(
        self,
        precise_emission: bool,
        choices: Vec<Option<layers::Layer>>,
        extras: usize,
    ) -> Vec<u8> {
        let [nx, ny, nz] = self.config.dims;
        let count = self.cells.len() + extras;
        let field_size = self.ids.len().next_multiple_of(FIELD_WIDTH) * 4;
        let meta_size = count.next_multiple_of(COLUMNS) * 4;
        let tile_size = meta_size * 4;
        let mut out = vec![0; 64 + field_size + meta_size + tile_size * 3];
        out[..8].copy_from_slice(if extras == 0 {
            b"SCCARDS1"
        } else {
            b"SCCARDS2"
        });
        out[40..44].copy_from_slice(&(extras as u32).to_le_bytes());
        let dims = [nx, ny, nz, count].map(|n| (n as u32).to_le_bytes());
        out[8..24].copy_from_slice(dims.as_flattened());
        let bounds = self
            .config
            .origin()
            .with(self.config.pitch)
            .map(f32::to_le_bytes);
        out[24..40].copy_from_slice(bounds.as_flattened());
        let (field, rest) = out[64..].split_at_mut(field_size);
        let (meta, rest) = rest.split_at_mut(meta_size);
        let (albedo, rest) = rest.split_at_mut(tile_size);
        let (normals, light) = rest.split_at_mut(tile_size);
        let squared = distance::transform(&self.ids, self.config.dims);
        let mut card = 0usize;
        let mut next = self.cells.len();
        for (i, &id) in self.ids.iter().enumerate() {
            if id == 0 {
                // floor(8·sqrt(d²)) exactly, saturating even an infinite line.
                field[i * 4 + 3] = (squared[i].min(1024) * 64).isqrt().min(255) as u8;
                continue;
            }
            // Assign final IDs in scan order for locality on neighbouring rays.
            field[4 * i..4 * i + 3].copy_from_slice(&(card as u32 + 1).to_le_bytes()[..3]);
            let cell = self.cells[id as usize - 1];
            let choice = choices.get(id as usize - 1).copied().flatten();
            let (primary, second) = self.projections(cell, choice);
            let mut store = |card: usize, (axis, samples): (usize, [Sample; 4])| {
                let xyz = [i % nx, i / (nx * nz), i / nx % nz, axis];
                meta[card * 4..card * 4 + 4].copy_from_slice(&xyz.map(|c| c as u8));
                let base = 2 * (card % COLUMNS) + 4 * COLUMNS * (card / COLUMNS);
                for (j, s) in samples.iter().enumerate() {
                    if s.area <= 0. {
                        continue;
                    }
                    let p = 4 * (base + j % 2 + 2 * COLUMNS * (j / 2));
                    albedo[p..p + 3]
                        .copy_from_slice(&s.material.diffuse.array().map(|x| byte(x.sqrt())));
                    albedo[p + 3] = 1 + (s.depth.clamp(0., 1.) * 254.).round() as u8;
                    normals[p..p + 2].copy_from_slice(&oct(s.normal));
                    normals[p + 2] = byte(s.area).max(1);
                    let energy = s.material.emission;
                    let rgb = energy.array().map(|x| byte((1. + x).log2() / 8.));
                    light[p..p + 3].copy_from_slice(&rgb);
                    if precise_emission && energy.max_component() > 0. {
                        light[p + 3] = super::card_energy::residual(rgb, energy.array());
                    }
                }
            };
            store(card, primary);
            if let Some(extra) = second {
                store(next, extra);
                // Keep the original primary IDs and sampling seeds. A set
                // high bit distinguishes a paired cell from a distance byte.
                let rank = count - 1 - next;
                field[i * 4 + 2] |= 128 | (((rank >> 8) & 7) as u8) << 4;
                field[i * 4 + 3] = rank as u8;
                meta[4 * card + 3] |= (rank >> 11) as u8 * 4;
                next += 1;
            }
            card += 1;
        }
        debug_assert_eq!(next, count);
        out
    }
}

fn byte(x: f32) -> u8 {
    (x * 255.).round() as u8
}

// Match frame.glsl including its nonnegative sign convention on the fold.
fn oct(n: V3) -> [u8; 2] {
    let v = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let channel = |x: f32, y: f32| {
        let a = if v.z >= 0. {
            x
        } else if x >= 0. {
            1. - y.abs()
        } else {
            y.abs() - 1.
        };
        byte(a * 0.5 + 0.5)
    };
    [channel(v.x, v.y), channel(v.y, v.x)]
}
