//! Budget a second projection only where it represents a distinct surface.
//! The default capture and unselected cells keep the original dominant tile.
use super::{Capture, Sample, MAX_CARDS};
use crate::math::{V3, ZERO};

pub(super) type Patch = (usize, [Sample; 4]);

#[derive(Clone, Copy)]
pub(super) enum Layer {
    Corner(u8),
    Parallel,
    Reverse(bool),
}

// Dominant-axis coverage is already projected. Suppress off-centre slivers
// and co-located patches of gently curved surfaces split over projection axes.
pub(super) fn measure(samples: &[Sample; 4]) -> (f32, V3) {
    let mut weight = 0.;
    let mut normal = ZERO;
    for s in samples {
        let area = s.area.min(1.);
        normal += s.normal * area;
        let support = if s.centered { 1. } else { 0.65 };
        weight += area * support * (1. + s.material.emission.max_component().min(1.));
    }
    (weight, normal.norm())
}

impl Capture {
    fn candidate(&self, cell: [u32; 3]) -> Option<(f32, Layer)> {
        let (axis, primary) = self.dominant(cell);
        let (_, normal) = measure(&primary);
        let mut best = 0.25;
        let mut selected = None;
        for (k, &index) in cell.iter().enumerate() {
            if index == 0 {
                continue;
            }
            let tile = &self.tiles[index as usize - 1];
            let (priority, layer) = if axis == k {
                let Some(sides) = &tile.sides else {
                    continue;
                };
                let (a, na) = measure(&sides[0].visible(k));
                let (b, nb) = measure(&sides[1].visible(k));
                // The two sides can have almost identical depth. Their
                // outward normals and receiver hemispheres still disagree.
                let side = na.dot(normal) >= nb.dot(normal);
                (
                    a.min(b) * (1. - na.dot(nb)).clamp(0., 1.),
                    Layer::Reverse(side),
                )
            } else {
                let (weight, other) = measure(&tile.visible(k));
                (
                    weight * ((1. - normal.dot(other)) * 2.).clamp(0., 1.),
                    Layer::Corner(k as u8),
                )
            };
            if priority > best {
                best = priority;
                selected = Some((best, layer));
            }
        }
        selected
    }

    pub(super) fn choose_layers(&self) -> (Vec<Option<Layer>>, usize) {
        let limit = self.secondary_cards.min(MAX_CARDS - self.cells.len());
        if limit == 0 {
            return (Vec::new(), 0);
        }
        let mut candidates: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .filter_map(|(i, &cell)| self.candidate(cell).map(|(score, layer)| (score, i, layer)))
            .collect();
        if candidates.len() > limit {
            candidates
                .select_nth_unstable_by(limit, |a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            candidates.truncate(limit);
        }
        let count = candidates.len();
        let mut choices = vec![None; self.cells.len()];
        for (_, index, layer) in candidates {
            choices[index] = Some(layer);
        }
        (choices, count)
    }

    pub(super) fn projections(
        &self,
        cell: [u32; 3],
        choice: Option<Layer>,
    ) -> (Patch, Option<Patch>) {
        let primary = self.dominant(cell);
        match choice {
            None => (primary, None),
            Some(Layer::Parallel) => {
                let axis = primary.0;
                let other = self.tiles[cell[axis] as usize - 1]
                    .parallel
                    .as_ref()
                    .unwrap();
                (primary, Some((axis, **other)))
            }
            Some(Layer::Corner(axis)) => {
                let k = axis as usize;
                (
                    primary,
                    Some((k, self.tiles[cell[k] as usize - 1].visible(k))),
                )
            }
            Some(Layer::Reverse(second)) => {
                let k = primary.0;
                let sides = self.tiles[cell[k] as usize - 1].sides.as_ref().unwrap();
                let j = usize::from(second);
                ((k, sides[1 - j].visible(k)), Some((k, sides[j].visible(k))))
            }
        }
    }
}
