//! Order transmissive shells without copying a full HDR frame per window.
//! Each batch can share the previous scene snapshot because its projected
//! panes do not overlap. Four overlapping layers keep the copy cost bounded.
use super::*;

const LIMIT: usize = 4;
const ROWS: usize = 64;
type Mask = [u128; ROWS];

#[derive(Clone, Copy)]
struct Rect {
    x: u128,
    y0: usize,
    y1: usize,
}

impl Rect {
    fn project(clip: M4, item: &Item, extent: V3) -> Option<Self> {
        let w = clip.row(3);
        let mut lo = ONE;
        let mut hi = -ONE;
        for i in 0..8 {
            let axis = |bit: i32| {
                if i & (1 << bit) == 0 {
                    -1.
                } else {
                    1.
                }
            };
            let local = extent * v(axis(0), axis(1), axis(2));
            let offset = item.data.rows.map(|r| V3::from(&r).dot(local));
            let p = item.center + V3::from(&offset);
            let d = V3::from(&w).dot(p) + w[3];
            if d <= 0.0001 {
                // A box straddling the eye plane has unbounded projection.
                return Some(Self {
                    x: !0,
                    y0: 0,
                    y1: ROWS - 1,
                });
            }
            let q = clip.transform(p) / d;
            lo = lo.min(q);
            hi = hi.max(q);
        }
        if lo.x >= hi.x || lo.y >= hi.y {
            return None;
        }
        let bin = |x: f32, n: usize| (((x * 0.5 + 0.5) * n as f32) as usize).min(n - 1);
        let left = bin(lo.x, 128);
        let right = bin(hi.x, 128);
        Some(Self {
            x: (u128::MAX << left) & (u128::MAX >> (127 - right)),
            y0: bin(lo.y, ROWS),
            y1: bin(hi.y, ROWS),
        })
    }
    fn overlaps(self, mask: &Mask) -> bool {
        mask[self.y0..=self.y1].iter().any(|row| row & self.x != 0)
    }
    fn mark(self, mask: &mut Mask) {
        for row in &mut mask[self.y0..=self.y1] {
            *row |= self.x;
        }
    }
}

impl Visibility {
    pub(crate) fn glass(&mut self, clip: M4, eye: V3, quality: u32) -> Vec<List> {
        if self.glass_items.is_empty() {
            return Vec::new();
        }
        let f = Frustum::new(clip);
        let forward = V3::from(&clip.row(3));
        let mut panes = Vec::new();
        for item in &self.glass_items {
            if !f.visible(item.center, item.radius) {
                continue;
            }
            let Some(lod) = Self::choose(item, View::Primary, eye, quality) else {
                continue;
            };
            let mesh = slot(item.kind, lod);
            if self.geometry[mesh].index_count == 0 {
                continue;
            }
            let Some(rect) = Rect::project(clip, item, self.geometry[slot(item.kind, 0)].extent)
            else {
                continue;
            };
            panes.push((forward.dot(item.center - eye), rect, mesh, item.data));
        }
        // Keep the nearest layers independent. If the limit is reached,
        // ordinary depth testing selects the closest of the remaining shells.
        panes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut masks = [[0; ROWS]; LIMIT];
        let mut batches: [Vec<(usize, Instance)>; LIMIT] = std::array::from_fn(|_| Vec::new());
        for (_, rect, mesh, instance) in panes {
            let layer = masks[..LIMIT - 1]
                .iter()
                .rposition(|mask| rect.overlaps(mask))
                .map_or(0, |i| i + 1);
            rect.mark(&mut masks[layer]);
            batches[layer].push((mesh, instance));
        }
        let mut output = Vec::new();
        for mut batch in batches.into_iter().rev().filter(|v| !v.is_empty()) {
            batch.sort_by_key(|(mesh, _)| *mesh);
            let mut list = List::empty();
            let mut first = 0;
            while first < batch.len() {
                let mesh = batch[first].0;
                let start = self.instances.len();
                while first < batch.len() && batch[first].0 == mesh {
                    self.instances.push(batch[first].1);
                    first += 1;
                }
                list.add(
                    mesh,
                    self.geometry[mesh].index_count,
                    start as u32,
                    (self.instances.len() - start) as u32,
                );
            }
            output.push(list);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{GLASS, HIDDEN};
    fn window(id: u32, x: f32, z: f32) -> Actor {
        let mut a = Actor::new(BOX, v(x, 0., z));
        a.id = id;
        a.flags = GLASS;
        a.size = v(1., 1., 0.006);
        a.mat.glow = 1.52;
        a.mat.metal = 0.6;
        a.range = 6.;
        a
    }
    fn camera() -> M4 {
        M4::perspective(1.0, 1.5, 0.02, 100., [0.; 2]).0
    }
    #[test]
    fn separate_glass_from_solids_and_batch_disjoint_panes() {
        let mut v = Visibility::new();
        let mut actors = [
            window(1, 1., -5.),
            window(2, -1., -5.),
            window(3, 0., -3.),
            window(4, 0., -1.),
            window(5, 0., 4.),
        ];
        actors[2].flags = 0;
        actors[3].flags |= HIDDEN;
        v.begin(&actors, &[], &[]);
        assert_eq!(v.total, 4);
        for view in [View::Primary, View::SunNear, View::Reflection] {
            let solid = v.collect(camera(), view, ZERO, 3);
            assert_eq!(solid.visible, 1);
        }
        let batches = v.glass(camera(), ZERO, 3);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].visible, 2);
        assert_eq!(batches[0].calls.len(), 1);
        let first = batches[0].calls[0].first;
        assert!((v.instances[first as usize].material[3] - 0.006).abs() < 1e-7);
        v.begin(&[], &[], &[]);
        assert!(v.glass(camera(), ZERO, 3).is_empty());
    }
    #[test]
    fn nearest_layers_draw_last_regardless_of_insertion_order() {
        let mut v = Visibility::new();
        let mut a: Vec<_> = (1..=12).map(|id| window(id, 0., -2. - id as f32)).collect();
        a.rotate_left(5);
        v.begin(&a, &[], &[]);
        let batches = v.glass(camera(), ZERO, 3);
        assert_eq!(batches.len(), LIMIT);
        assert_eq!(batches.iter().map(|l| l.visible).sum::<u32>(), 12);
        for (i, batch) in batches.iter().rev().take(LIMIT - 1).enumerate() {
            assert_eq!(batch.visible, 1);
            assert_eq!(
                v.instances[batch.calls[0].first as usize].color_id[3],
                (i + 1) as f32
            );
        }
    }
    #[test]
    fn pane_records_keep_optics_and_reject_invalid_ior() {
        let mut a = window(1, 0., -2.).encode();
        let pane = Actor::decode(&a).unwrap();
        assert_eq!(pane.mat.glow, 1.52);
        assert_eq!(pane.range, 6.);
        a[17] = 0.;
        assert!(Actor::decode(&a).is_none());
    }
}
