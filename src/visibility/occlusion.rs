//! A depth proof belongs to exactly one camera and one submitted set of
//! transforms. Never reuse the main view for the sun, mirror or probe views.
use super::*;
use crate::occlusion::{DepthPyramid, Stats as Raster};

#[derive(Default, Debug, Clone, Copy)]
pub struct OcclusionStats {
    pub enabled: bool,
    pub raster: Raster,
    pub tested: u32,
    pub hidden: u32,
    pub cluster_tests: u32,
    pub hidden_clusters: u32,
}

#[derive(Default)]
pub(super) struct State {
    disabled: bool,
    pub(super) prepared: bool,
    depth: DepthPyramid,
    stats: OcclusionStats,
}

fn matrix(data: &Instance) -> M4 {
    let [a, b, c] = data.rows;
    M4([
        a[0], b[0], c[0], 0., a[1], b[1], c[1], 0., a[2], b[2], c[2], 0., a[3], b[3], c[3], 1.,
    ])
}

impl State {
    pub(super) fn clear(&mut self) {
        self.prepared = false;
        self.stats = OcclusionStats {
            enabled: !self.disabled,
            ..Default::default()
        };
    }
    fn add(&mut self, item: &Item) {
        // Only this built-in kind guarantees a closed, solid, uncut unit
        // cube at every LOD. In particular, never fill a proxy's AABB.
        if item.kind == BOX {
            self.depth.add_box(matrix(&item.data));
        }
    }
    fn obscured(&self, data: &Instance, center: V3, extent: V3) -> bool {
        let xyz = data.rows.map(|r| V3::from(&r).abs().dot(extent));
        let m = matrix(data);
        let wc = m.transform(center);
        // Absolute terms matter when large local coords cancel translation.
        let margin = V3::from(&data.rows.map(|r| {
            (V3::from(&r).abs().dot(center.abs() + extent) + r[3].abs() + 1.) * 16. * f32::EPSILON
        }));
        self.depth.hidden(wc, V3::from(&xyz) + margin)
    }
    pub(super) fn object(&mut self, item: &Item, geo: &Geometry) -> bool {
        if !self.prepared || geo.deformed || geo.index_count == 0 {
            return false;
        }
        self.stats.tested += 1;
        let hidden = self.obscured(&item.data, geo.center, geo.extent);
        self.stats.hidden += u32::from(hidden);
        hidden
    }
    #[cfg(feature = "virtual_geometry")]
    pub(super) fn node(&mut self, data: &Instance, node: &crate::cluster::Node) -> bool {
        if !self.prepared {
            return false;
        }
        self.stats.cluster_tests += 1;
        let hidden = self.obscured(data, node.center, node.extent);
        self.stats.hidden_clusters += u32::from(hidden);
        hidden
    }
}

impl Visibility {
    /// Toggles primary-view occlusion. Frustum selection remains active.
    pub fn set_occlusion(&mut self, enabled: bool) {
        self.occlusion.disabled = !enabled;
        self.occlusion.clear();
    }
    pub fn occlusion_stats(&self) -> OcclusionStats {
        self.occlusion.stats
    }
    pub(crate) fn prepare_occlusion(&mut self, stable: M4, frustum: M4, width: u32, height: u32) {
        let s = &mut self.occlusion;
        s.clear();
        if s.disabled {
            return;
        }
        let f = Frustum::new(frustum);
        s.depth.begin(stable, width, height);
        for item in &self.dynamic_items {
            if item.kind == BOX && f.visible(item.center, item.radius) {
                s.add(item)
            }
        }
        // The procedural environment contains no walls. Its only solid box
        // is the generic infinite stage under the camera.
        #[cfg(feature = "partition")]
        for group in [&self.world.near, &self.world.far] {
            group.index.visit(&f, |idx| s.add(&group.items[idx]));
        }
        s.depth.finish();
        s.stats.raster = s.depth.stats();
        s.prepared = s.stats.raster.covered > 0;
    }
}
#[cfg(all(test, not(feature = "desktop")))]
mod tests {
    use super::*;
    use crate::scene::{Camera, HIDDEN};

    fn wall() -> Actor {
        let mut a = Actor::new(BOX, v(0., 0., 4.));
        a.id = 1;
        a.size = v(6., 5., 0.25);
        a
    }
    fn view(v: &mut Visibility, actors: &[Actor]) -> List {
        let eye = Z * 10.;
        let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
        v.begin(actors, &[], &[]);
        v.prepare_occlusion(clip, clip, 800, 800);
        v.collect(clip, View::Primary, eye, 2)
    }
    #[test]
    fn unrelated_views_and_animated_meshes_do_not_drop_draws() {
        let mut scene = Visibility::new();
        let mut ball = Actor::new(SPHERE, ZERO);
        ball.id = 2;
        let mut a = [wall(), ball];
        let first = view(&mut scene, &a);
        assert_eq!(first.visible, 1);
        assert_eq!(scene.occlusion_stats().hidden, 1);
        let eye = Z * 10.;
        let clip = Camera::new(eye, ZERO, 70.).matrices(1., [0., 0.]).0;
        for pass in [View::Reflection, View::SunNear, View::SunFar] {
            assert_eq!(scene.collect(clip, pass, eye, 2).visible, 2);
        }
        scene.set_occlusion(false);
        assert_eq!(view(&mut scene, &a).visible, 2);
        assert_eq!(scene.occlusion_stats().hidden, 0);
        scene.set_occlusion(true);
        a[0].flags = HIDDEN;
        assert_eq!(view(&mut scene, &a).visible, 1);
        assert_eq!(scene.occlusion_stats().raster.covered, 0);

        // A custom polygon that can move with the wind must be submitted.
        let mut m = Mesh::default();
        m.cuboid(ZERO, ONE, crate::mesh::Finish(ONE, -4.));
        scene.custom(CUSTOM, &m);
        ball.kind = CUSTOM;
        assert_eq!(view(&mut scene, &[wall(), ball]).visible, 2);
    }
    #[test]
    #[cfg(feature = "partition")]
    fn streamed_occluder_disappears_when_edited_out() {
        use crate::partition::{cook, Asset, Cell, Stream};
        let mut cell = Cell::new(0, 0);
        cell.push(wall()).unwrap();
        cell.proxy(wall()).unwrap();
        let data = cook(32., &[cell]).unwrap();
        let mut s = Stream::new(Asset::from_bytes(data).unwrap());
        let mut scene = Visibility::new();
        let ball = [Actor::new(SPHERE, ZERO)];
        assert!(s.update(Z * 10.));
        scene.sync_partition(&s, true);
        view(&mut scene, &ball);
        assert_eq!(scene.occlusion_stats().hidden, 1);
        s.set_hidden(0, 1, true).unwrap();
        s.update(Z * 10.);
        scene.sync_partition(&s, true);
        assert_eq!(view(&mut scene, &ball).visible, 1);
        assert_eq!(scene.occlusion_stats().hidden, 0);
    }
    #[test]
    #[cfg(feature = "virtual_geometry")]
    fn transformed_clusters_and_page_requests_respect_the_wall() {
        use crate::virtual_geometry::Asset;
        let mut m = Mesh::default();
        for j in 0..28 {
            let z = j as f32 * 0.25;
            m.cuboid(v(3., 0., z), ONE * 0.2, crate::mesh::BASE);
        }
        let bytes = crate::cluster::build_with(&m, Default::default()).unwrap();
        let mut scene = Visibility::new();
        scene.mount(0, Asset::from_bytes(bytes).unwrap()).unwrap();
        let mut a = Actor::new(CUSTOM, v(-1.5, 0., -2.));
        a.size = v(0.5, 1.3, 0.5);
        a.id = 2;
        scene.virtual_geometry.height = 800;
        let list = view(&mut scene, &[wall(), a]);
        assert_eq!(list.visible, 1);
        assert_eq!(scene.occlusion_stats().hidden_clusters, 1);
        assert_eq!(scene.virtual_geometry.stats().requested, 0);
        assert!(view(&mut scene, &[a]).visible > 0);
        assert_eq!(scene.occlusion_stats().hidden_clusters, 0);
    }
}
