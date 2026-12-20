//! Conservative world boxes of old and new depth-writing poses. A moving
//! gameplay actor belongs to the separate moving-shadow pass and does not
//! dirty a static page. Unbounded edits use the ordinary full flush.
use super::{slot, Geometry, Visibility};
use crate::{
    math::V3,
    shadow_pages::{CasterBounds, ShadowPages},
};

#[derive(Default)]
pub(super) struct Changes {
    all: bool,
    regions: Vec<CasterBounds>,
}

impl Changes {
    pub fn begin(&mut self, all: bool) {
        self.all = all;
        self.regions.clear();
    }
    pub fn add(&mut self, geometry: &[Geometry], (kind, rows): (u32, [[f32; 4]; 3])) {
        if self.all || self.regions.len() >= 128 {
            self.all = true;
            return;
        }
        let shape = geometry[slot(kind, 0)];
        let center = rows.map(|r| V3::from(&r).dot(shape.center) + r[3]);
        let half = rows.map(|r| V3::from(&r).abs().dot(shape.extent));
        self.regions.push(CasterBounds {
            center: V3::from(&center),
            half: V3::from(&half),
        });
    }
}
impl Visibility {
    /// Returns true if an all-page flush is necessary.
    pub(crate) fn update_sun_pages(&self, pages: &mut ShadowPages) -> bool {
        if self.sun_changes.all || !pages.stability_stats().enabled {
            return true;
        }
        pages.evict_casters(&self.sun_changes.regions);
        false
    }
}
