//! The GPU may prioritize or defer an already-admissible refinement. It
//! never supplies a page address or a decoding budget. Keep the CPU's
//! original missing sibling list as the authority, including on failure.
use super::*;

const UNKNOWN: u32 = u32::MAX;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "gpu")]
extern "C" {
    fn geometry_feedback(labels: *mut u32, count: usize) -> i32;
}

#[derive(Default)]
pub(super) struct Refinements {
    // Sorted logical parents, mount generations and returned priority bits.
    labels: Vec<[u32; 3]>,
}

fn parent(models: &BTreeMap<u32, Model>, (slot, page): Key) -> u32 {
    (slot << 18) | models[&slot].catalog.nodes[page as usize].parent
}

impl Refinements {
    #[cfg(target_arch = "wasm32")]
    pub(super) fn active() -> bool {
        // SAFETY: The zero-length capability query touches no memory.
        unsafe { geometry_feedback(std::ptr::null_mut(), 0) > 0 }
    }

    pub(super) fn mark(
        &mut self,
        models: &BTreeMap<u32, Model>,
        todo: &[(f32, Key)],
        nodes: &mut [JobNode],
        threshold: f32,
    ) {
        self.labels.clear();
        // Keep one entry for all placements and both missing children. The
        // shader takes the maximum priority among all surviving placements.
        self.labels.extend(
            todo.iter()
                .map(|&(_, key)| [parent(models, key), models[&key.0].generation, UNKNOWN]),
        );
        self.labels.sort_unstable_by_key(|row| row[0]);
        self.labels.dedup_by_key(|row| row[0]);
        let mut i = 0;
        for node in nodes {
            let logical = node.links[2];
            while i < self.labels.len() && self.labels[i][0] < logical {
                i += 1;
            }
            if i == self.labels.len() {
                break;
            }
            if self.labels[i][0] == logical && node.extent_threshold[3] < 0. {
                // Use unused high bits above the six-bit tree depth. Keep
                // the terminal sign, so these parents cannot split early.
                node.links[3] |= (1 + i as u32) << 6;
                node.extent_threshold[3] = -1. - threshold;
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn gather(&mut self) -> bool {
        // SAFETY: The host synchronously matches this initialized table to
        // the latest completed map, writing only each row's priority word.
        // No Wasm pointer survives the call. A rejected map fails open.
        unsafe { geometry_feedback(self.labels.as_mut_ptr().cast(), self.labels.len()) > 0 }
    }

    pub(super) fn prioritize(
        &self,
        models: &BTreeMap<u32, Model>,
        todo: &mut Vec<(f32, Key)>,
        stats: &mut Stats,
    ) {
        todo.retain_mut(|(priority, key)| {
            let logical = parent(models, *key);
            let Ok(i) = self.labels.binary_search_by_key(&logical, |row| row[0]) else {
                return true;
            };
            let [_, generation, bits] = self.labels[i];
            if generation != models[&key.0].generation {
                return true;
            }
            if bits == UNKNOWN {
                // Await this frontier's first result. Keep the request visible
                // in stats so streaming hosts do not conclude the view settled.
                return false;
            }
            if bits == 0 {
                stats.requested = stats.requested.saturating_sub(1);
                return false;
            }
            let score = f32::from_bits(bits);
            if score.is_finite() && score > 0. {
                *priority = score;
            }
            true
        });
        if stats.requested == 0 {
            stats.fallbacks = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::virtual_geometry::tests::{external, model, reply, step};

    #[test]
    fn one_refinement_per_parent_even_with_shared_placements() {
        let bytes = model();
        let mut c = Cache::default();
        c.install(0, external(&bytes)).unwrap();
        step(&mut c, 3);
        let mut plan = Plan::default();
        assert!(plan.build(&c.models, &c.work, &c.draws, 0, 0.5, true));
        let f = &mut plan.feedback;
        f.mark(&c.models, &c.todo, &mut plan.nodes, 0.5);
        assert_eq!(f.labels, [[0, c.models[&0].generation, UNKNOWN]]);
        assert_eq!(plan.nodes.len(), 3);
        for n in &plan.nodes {
            assert_eq!(n.links[3], 1 << 6);
            assert_eq!(n.extent_threshold[3], -1.5);
        }
        let apply = |f: &Refinements| {
            let mut queue = c.todo.clone();
            let mut stats = c.stats;
            f.prioritize(&c.models, &mut queue, &mut stats);
            (queue, stats)
        };
        let (waiting, stats) = apply(f);
        assert!(waiting.is_empty());
        assert_eq!(stats.requested, 2);
        f.labels[0][2] = 0;
        let (hidden, stats) = apply(f);
        assert!(hidden.is_empty());
        assert_eq!((stats.requested, stats.fallbacks), (0, 0));
        f.labels[0][2] = 123f32.to_bits();
        assert_eq!(
            apply(f).0.iter().map(|x| x.0).collect::<Vec<_>>(),
            [123., 123.]
        );
        f.labels[0][2] = f32::NAN.to_bits();
        assert_eq!(apply(f).0, c.todo);
        f.labels[0][2] = 0;
        f.labels[0][1] += 1;
        assert_eq!(apply(f).0, c.todo);
    }

    #[test]
    fn feedback_lifts_both_missing_children_without_splitting_their_parent() {
        let bytes = model();
        let mut c = Cache::default();
        c.install(0, external(&bytes)).unwrap();
        step(&mut c, 1);
        for req in c.take_requests() {
            assert!(reply(&mut c, req, &bytes).unwrap());
        }
        step(&mut c, 1);
        let mut p = Plan::default();
        assert!(p.build(&c.models, &c.work, &c.draws, 0, 0., false));
        let f = &mut p.feedback;
        f.mark(&c.models, &c.todo, &mut p.nodes, 0.);
        assert_eq!(f.labels.len(), 2);
        assert_eq!(p.nodes[0].links[3], 0);
        f.labels[0][2] = 5f32.to_bits();
        f.labels[1][2] = 99f32.to_bits();
        f.prioritize(&c.models, &mut c.todo, &mut c.stats);
        assert_eq!(c.todo.len(), 4);
        for (i, label) in f.labels.iter().enumerate() {
            let scored: Vec<_> = c
                .todo
                .iter()
                .filter(|x| parent(&c.models, x.1) == label[0])
                .map(|x| x.0)
                .collect();
            let priority = if i == 0 { 5. } else { 99. };
            assert_eq!(scored, [priority, priority]);
            assert_eq!(p.nodes[1 + i].links[3] >> 6, i as u32 + 1);
            assert_eq!(p.nodes[1 + i].extent_threshold[3], -1.);
        }
    }
}
