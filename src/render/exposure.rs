//! Scene-referred camera meter, exposure compensation and film controls.
//! Scene luminance never crosses the CPU boundary. Only settings, elapsed
//! simulation time and the history reset bit are submitted here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub key: f32,
    pub min_ev: f32,
    pub max_ev: f32,
    pub strength: f32,
    pub brighten: f32,
    pub darken: f32,
    pub grade: f32,
    pub warmth: f32,
    pub tint: f32,
    pub toe: f32,
    /// Scene-linear RGB stop offsets around shadows, midtones and highlights.
    pub balance: [[f32; 3]; 3],
}

impl Config {
    pub fn new(
        [key, min_ev, max_ev, strength, brighten, darken, grade, warmth, tint, toe]: [f32; 10],
    ) -> Option<Self> {
        if !(0.001..=2.).contains(&key)
            || !(-8.0..=8.).contains(&min_ev)
            || !(min_ev..=8.).contains(&max_ev)
            || ![strength, grade].iter().all(|n| (0.0..=1.).contains(n))
            || ![brighten, darken].iter().all(|n| (0.01..=20.).contains(n))
            || ![warmth, tint, toe].iter().all(|n| (-1.0..=1.).contains(n))
        {
            return None;
        }
        Some(Self {
            key,
            min_ev,
            max_ev,
            strength,
            brighten,
            darken,
            grade,
            warmth,
            tint,
            toe,
            balance: [[0.; 3]; 3],
        })
    }
    pub fn with_balance(mut self, balance: [[f32; 3]; 3]) -> Option<Self> {
        if !balance.iter().flatten().all(|v| (-2.0..=2.0).contains(v)) {
            return None;
        }
        self.balance = balance;
        Some(self)
    }
}
impl Default for Config {
    fn default() -> Self {
        Self::new([0.18, -2., 2., 0., 1.5, 3., 0., 0., 0., 0.]).unwrap()
    }
}

#[derive(Default)]
pub(super) struct History {
    last: Option<(f32, Config)>,
}

impl History {
    pub fn step(&mut self, c: Config, time: f32, reset: bool, debug: bool) -> [[f32; 4]; 6] {
        let active = c.strength > 0. && !debug && time.is_finite();
        let delta = self.last.and_then(|(old, previous)| {
            let dt = time - old;
            // Do not fade between different light rigs, seeks or camera cuts.
            (active && !reset && c == previous && (0.0..=0.5).contains(&dt)).then_some(dt)
        });
        self.last = active.then_some((time, c));
        let [shadows, midtones, highlights] = c.balance.map(|[r, g, b]| [r, g, b, 0.]);
        [
            [c.key, c.min_ev, c.max_ev, c.strength],
            [
                c.brighten,
                c.darken,
                delta.unwrap_or(0.),
                f32::from(delta.is_none()),
            ],
            [c.grade, c.warmth, c.tint, c.toe],
            shadows,
            midtones,
            highlights,
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_valid_controls_are_accepted() {
        let good = [0.18, -2., 2., 1., 1.5, 3., 1., 0., 0., 0.];
        assert!(Config::new(good).is_some());
        for i in 0..10 {
            for bad in [f32::NAN, f32::INFINITY, 99.] {
                let mut candidate = good;
                candidate[i] = bad;
                assert!(Config::new(candidate).is_none());
            }
        }
        let mut bad = good;
        bad[1] = 3.;
        assert!(Config::new(bad).is_none());
    }
    #[test]
    fn cuts_freezes_seeks_and_debug_views() {
        let mut h = History::default();
        let mut c = Config {
            strength: 1.,
            ..Default::default()
        };
        assert_eq!(h.step(c, 0., false, false)[1][3], 1.);
        assert_eq!(h.step(c, 0.125, false, false)[1][2..], [0.125, 0.]);
        assert_eq!(h.step(c, 0.125, false, false)[1][2..], [0., 0.]);
        assert_eq!(h.step(c, 0.25, true, false)[1][3], 1.);
        assert_eq!(h.step(c, 0.12, false, false)[1][3], 1.);
        h.step(c, 0.25, false, true);
        assert_eq!(h.step(c, 0.32, false, false)[1][3], 1.);
        c.key *= 0.5;
        assert_eq!(h.step(c, 0.4, false, false)[1][3], 1.);
        assert_eq!(h.step(c, 2., false, false)[1][3], 1.);
    }
}
