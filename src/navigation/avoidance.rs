use crate::math::V3;

/// A translating disc in the XZ plane. Position and radius share world
/// units. Vertical separation is deliberately caller-controlled, so a
/// bridge and a ground-level path may have independent obstacle sets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Obstacle {
    pub pos: V3,
    pub velocity: V3,
    pub radius: f32,
}

impl Obstacle {
    pub fn valid(self) -> bool {
        self.pos.finite() && self.velocity.finite() && self.radius.is_finite() && self.radius >= 0.
    }
    /// First contact of two moving discs in [0, horizon], in seconds.
    /// Includes initial overlap, tangency, stationary discs and point agents.
    pub fn contact_time(self, other: Self, horizon: f32) -> Option<f32> {
        if !self.valid() || !other.valid() || horizon < 0. || !horizon.is_finite() {
            return None;
        }
        let diff = |a: f32, b: f32| f64::from(a) - f64::from(b);
        let x = diff(self.pos.x, other.pos.x);
        let z = diff(self.pos.z, other.pos.z);
        let dx = diff(self.velocity.x, other.velocity.x);
        let dz = diff(self.velocity.z, other.velocity.z);
        let radius = f64::from(self.radius) + f64::from(other.radius);
        let c = x * x + z * z - radius * radius;
        if c <= 0. {
            return Some(0.);
        }
        let b = x * dx + z * dz;
        if b >= 0. {
            return None;
        }
        let a = dx * dx + dz * dz;
        // The determinant form avoids subtracting two large squared
        // distances when the relative path is nearly radial.
        let cross = x * dz - z * dx;
        let discriminant = a * radius * radius - cross * cross;
        if discriminant < 0. {
            return None;
        }
        let t = c / (-b + discriminant.sqrt());
        (t <= f64::from(horizon)).then_some(t as f32)
    }
    /// Earliest collision, in input order on a tie. Invalid entries are
    /// ignored. This function performs no allocation.
    pub fn first_contact(self, others: &[Self], horizon: f32) -> Option<(usize, f32)> {
        let mut selected = None;
        let mut end = horizon;
        for (i, &other) in others.iter().enumerate() {
            if let Some(t) = self.contact_time(other, end) {
                if t < end || selected.is_none() {
                    selected = Some((i, t));
                    end = t;
                }
            }
        }
        selected
    }
}
