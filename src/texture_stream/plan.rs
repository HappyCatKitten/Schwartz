//! Merge overlapping UV rectangles into one bit mask per tile row. A
//! 16384-pixel axis fits in 128 bits. Oversubscription is solved by stopping
//! subdivision at coarser pages, rather than requesting a rotating subset.
use super::{Catalog, Demand};

const EXACT: u8 = 1;
const NEEDED: u8 = 2;
const SELECTED: u8 = 4;

pub(super) struct Plan {
    rows: Vec<u128>,
    previous: Vec<u128>,
    flags: Vec<u8>,
    capacity: u32,
    pub exact: Vec<u32>,
    pub targets: Vec<u32>,
    pub limited: u32,
}

fn span(a: f32, b: f32, n: u32, repeat: bool) -> (u32, u32) {
    // Scale before rounding, keeping the right endpoint exclusive. Working
    // in f64 also avoids overflow for an extremely zoomed-out finite range.
    let lo = f64::from(a.min(b)) * f64::from(n);
    let hi = f64::from(a.max(b)) * f64::from(n);
    if repeat {
        let start = lo.floor().rem_euclid(f64::from(n)) as u32;
        let count = (hi.ceil() - lo.floor()).clamp(1., f64::from(n)) as u32;
        (start % n, count)
    } else {
        let start = lo.floor().clamp(0., f64::from(n - 1)) as u32;
        let end = hi.ceil().clamp(f64::from(start + 1), f64::from(n)) as u32;
        (start, end - start)
    }
}
fn bits(n: u32) -> u128 {
    if n == 128 {
        u128::MAX
    } else {
        (1u128 << n) - 1
    }
}
impl Plan {
    pub fn new(c: &Catalog) -> Self {
        let n = (c.levels[0].h * (c.max_mip + 1)) as usize;
        Self {
            rows: vec![0; n],
            previous: vec![0; n],
            flags: vec![0; c.pages as usize],
            capacity: 0,
            exact: Vec::new(),
            targets: Vec::new(),
            limited: 0,
        }
    }
    pub fn selected(&self, id: u32) -> bool {
        self.flags[id as usize] & SELECTED != 0
    }
    pub fn update(&mut self, c: &Catalog, demands: &[Demand], slots: u32) -> bool {
        self.rows.fill(0);
        let band = c.levels[0].h;
        for d in demands {
            if !d.min.into_iter().chain(d.max).all(f32::is_finite) {
                continue;
            }
            let mip = d.mip.min(c.max_mip);
            let [w, h] = c.tile_count(mip);
            let (x, width) = span(d.min[0], d.max[0], w, c.repeat);
            let (y, height) = span(d.min[1], d.max[1], h, c.repeat);
            let end = width.min(w - x);
            let mask = (bits(end) << x) | bits(width - end);
            for row in y..y + height {
                self.rows[(mip * band + row % h) as usize] |= mask;
            }
        }
        if self.rows == self.previous && self.capacity == slots {
            return false;
        }
        self.capacity = slots;
        self.flags.fill(0);
        self.exact.clear();
        for mip in (0..=c.max_mip).rev() {
            let level = c.levels[mip as usize];
            for y in 0..level.h {
                let mut row = self.rows[(mip * band + y) as usize];
                while row != 0 {
                    let page = level.first + y * level.w + row.trailing_zeros();
                    self.exact.push(page);
                    self.flags[page as usize] = EXACT | NEEDED;
                    row &= row - 1;
                }
            }
        }
        std::mem::swap(&mut self.previous, &mut self.rows);
        self.select(c, slots);
        true
    }
    pub fn resize(&mut self, c: &Catalog, slots: u32) {
        self.capacity = slots;
        self.flags.fill(0);
        for &id in &self.exact {
            self.flags[id as usize] = EXACT | NEEDED;
        }
        self.select(c, slots);
    }
    fn select(&mut self, c: &Catalog, slots: u32) {
        self.targets.clear();
        self.flags[0] |= SELECTED;
        self.limited = 0;
        if self.exact.len() + usize::from(self.flags[0] & EXACT == 0) <= slots as usize {
            // A sparse request gets exactly its leaf pages without paying for
            // a chain of intermediate parents first.
            for &id in &self.exact {
                if id != 0 {
                    self.targets.push(id);
                    self.flags[id as usize] |= SELECTED;
                }
            }
        } else {
            self.coarsen(c, slots);
            for (id, &flags) in self.flags.iter().enumerate().skip(1) {
                if flags & SELECTED != 0 {
                    self.targets.push(id as u32)
                } else if flags & EXACT != 0 {
                    self.limited += 1
                }
            }
        }
    }
    fn coarsen(&mut self, c: &Catalog, slots: u32) {
        // Mark every ancestor of visible leaves, including rectangular
        // levels where only one axis still subdivides.
        for pair in c.levels[..=c.max_mip as usize].windows(2) {
            let child = pair[0];
            let parent = pair[1];
            for y in 0..child.h {
                for x in 0..child.w {
                    if self.flags[(child.first + y * child.w + x) as usize] & NEEDED != 0 {
                        self.flags[(parent.first + y / 2 * parent.w + x / 2) as usize] |= NEEDED;
                    }
                }
            }
        }
        let mut count = 1;
        for pair in c.levels[..=c.max_mip as usize].windows(2).rev() {
            let child = pair[0];
            let parent = pair[1];
            let nx = child.w / parent.w;
            let ny = child.h / parent.h;
            for y in 0..parent.h {
                for x in 0..parent.w {
                    let id = (parent.first + y * parent.w + x) as usize;
                    if self.flags[id] & SELECTED == 0 {
                        continue;
                    }
                    let mut children = [0; 4];
                    let mut n = 0;
                    for v in 0..ny {
                        for u in 0..nx {
                            let k = (child.first + (y * ny + v) * child.w + x * nx + u) as usize;
                            if self.flags[k] & NEEDED != 0 {
                                children[n] = k;
                                n += 1;
                            }
                        }
                    }
                    if n == 0 {
                        continue;
                    }
                    // Preserve the root and explicit coarse requests. A
                    // partially refinable group keeps its covering parent.
                    if id != 0 && self.flags[id] & EXACT == 0 && count + n as u32 - 1 <= slots {
                        self.flags[id] &= !SELECTED;
                        count -= 1;
                    }
                    for &k in &children[..n] {
                        if count == slots {
                            break;
                        }
                        self.flags[k] |= SELECTED;
                        count += 1;
                    }
                }
            }
        }
    }
}
