//! Adapter compiled inside the runtime module. Game::new and the ordinary
//! projectile pool recreate all object handles before any saved state is read.
use super::{Game, GameState, BALL_POOL};
use crate::{
    checkpoint::codec::*,
    math::{Quat, V3},
    physics::STEP,
    scene::{
        kind::{POINT, SPAWN},
        Actor, Scatter, Scene, Surface, GLASS, MAX_ACTORS, RECT_LIGHT, SPLASH_COUNT, SPOT_LIGHT,
        SWITCH,
    },
};

const MAX_RUNTIME_ACTORS: usize = MAX_ACTORS + BALL_POOL + 15;
type Pose = (V3, Quat);

fn check_actor(a: &Actor) -> Result<()> {
    require(
        within(a.pos, MAX_POSITION)
            && within(a.rot, 36_000.)
            && within(a.size, 4096.)
            && a.size.min_component() > 0.
            && within(a.mat.color, 32.)
            && a.mat.color.min_component() >= 0.
            && (0.0..=1.).contains(&a.mat.rough)
            && (0.0..=1.).contains(&a.mat.metal)
            && (0.0..=65_536.).contains(&a.mat.glow)
            && (crate::scene::finish::MIN_TEXTURE..=255).contains(&a.mat.texture)
            && (0.0..=65_536.).contains(&a.range)
            && a.flags & !(0x1ff | RECT_LIGHT | GLASS) == 0
            && (a.flags & GLASS == 0
                || (!matches!(a.kind, POINT | SPAWN)
                    && (1.0..=2.5).contains(&a.mat.glow)
                    && (0.05..=500.).contains(&a.range)))
            && (a.flags & RECT_LIGHT == 0 || (a.kind == POINT && a.flags & SPOT_LIGHT == 0)),
        "invalid runtime actor appearance",
    )
}
fn write_actor(out: &mut Writer, a: &Actor) -> Result<()> {
    check_actor(a)?;
    out.word(a.id);
    out.word(a.kind);
    out.word(a.flags);
    out.vec(a.pos);
    out.vec(a.rot);
    out.vec(a.size);
    out.vec(a.mat.color);
    out.scalar(a.mat.rough);
    out.scalar(a.mat.metal);
    out.scalar(a.mat.glow);
    out.word(a.mat.texture as u32);
    out.scalar(a.range);
    Ok(())
}
fn read_actor(r: &mut Reader<'_>, a: &mut Actor) -> Result<()> {
    require(
        r.word()? == a.id && r.word()? == a.kind,
        "runtime actor identity differs",
    )?;
    a.flags = r.word()?;
    a.pos = r.vec()?;
    a.rot = r.vec()?;
    a.size = r.vec()?;
    a.mat = Surface {
        color: r.vec()?,
        rough: r.scalar()?,
        metal: r.scalar()?,
        glow: r.scalar()?,
        texture: r.word()? as i32,
    };
    a.range = r.scalar()?;
    check_actor(a)
}
fn check_pose((p, q): Pose) -> Result<()> {
    require(within(p, MAX_POSITION) && valid_q(q), "invalid actor pose")
}

#[test]
fn checkpoint_preserves_glass_optics() {
    let mut pane = Actor::new(crate::scene::kind::BOX, crate::math::ZERO);
    pane.id = 1;
    pane.flags = GLASS;
    pane.range = 5.508;
    pane.mat.glow = 1.52;
    pane.mat.metal = 0.6;
    let mut out = Writer::default();
    write_actor(&mut out, &pane).unwrap();
    let mut restored = Actor::new(pane.kind, pane.pos);
    restored.id = 1;
    read_actor(&mut Reader(&out.0), &mut restored).unwrap();
    assert_eq!(restored.flags, GLASS);
    assert_eq!(restored.range, pane.range);
    assert_eq!(restored.mat.glow, pane.mat.glow);
    assert_eq!(restored.mat.metal, pane.mat.metal);
    for bad in [0., 0.9, 3., f32::NAN] {
        restored.mat.glow = bad;
        assert!(check_actor(&restored).is_err());
    }
}

#[test]
fn checkpoint_preserves_rectangular_light_flags_and_thin_panels() {
    use crate::{math::v, scene::kind::BOX};

    let mut source = Actor::new(POINT, v(1., 2., 3.));
    source.id = 1;
    source.flags = RECT_LIGHT;
    source.size = v(0.32, 0.01, 1.);
    let mut out = Writer::default();
    write_actor(&mut out, &source).unwrap();
    let mut restored = Actor::new(POINT, source.pos);
    restored.id = source.id;
    let mut input = Reader(&out.0);
    read_actor(&mut input, &mut restored).unwrap();
    input.end().unwrap();
    assert_eq!(restored.flags, RECT_LIGHT);
    assert_eq!(restored.size, source.size);
    for (kind, flags) in [
        (POINT, RECT_LIGHT | SPOT_LIGHT),
        (BOX, RECT_LIGHT),
        (POINT, 1024),
    ] {
        restored.kind = kind;
        restored.flags = flags;
        assert!(check_actor(&restored).is_err());
    }
}

impl Game {
    fn check_game(&self) -> Result<()> {
        let s = &self.state;
        let n = self.actors.len();
        require(
            n <= MAX_RUNTIME_ACTORS
                && self.previous.len() == n
                && self.poses.len() == n
                && self.transforms.len() == n
                && self.hidden.len() == n,
            "runtime actor buffers disagree",
        )?;
        require(
            self.projectiles.len() <= BALL_POOL
                && (s.thrown as usize).min(BALL_POOL) <= self.projectiles.len()
                && s.thrown <= 100_000_000,
            "inconsistent projectile pool",
        )?;
        require(
            s.collected <= s.total
                && s.total <= MAX_ACTORS as u32
                && (s.near_switch == 0
                    || self
                        .actors
                        .iter()
                        .any(|a| a.id == s.near_switch && a.action == SWITCH))
                && s.events & !127 == 0,
            "invalid gameplay counters or switch",
        )?;
        require(
            (0.0..=MAX_CLOCK).contains(&s.time)
                && (0.0..STEP).contains(&self.time_remaining)
                && (-MAX_CLOCK..=0.16).contains(&self.throw_timer)
                && within(self.old_feet, MAX_POSITION)
                && self.next_splash < SPLASH_COUNT,
            "invalid gameplay clock or interpolation",
        )?;
        if let Some((p, strength)) = self.last_impact {
            require(
                within(p, MAX_POSITION) && (0.0..=1.0e9).contains(&strength),
                "invalid last impact",
            )?;
        }
        for &[x, z, t, amplitude] in &self.splashes {
            require(
                x.abs() <= MAX_POSITION
                    && z.abs() <= MAX_POSITION
                    && (0.0..=MAX_CLOCK).contains(&t)
                    && (amplitude == -1. || (0.0..=2.).contains(&amplitude)),
                "invalid water entry",
            )?;
        }
        Ok(())
    }

    pub(crate) fn write_game(&self, out: &mut Writer, scene: &Scene) -> Result<()> {
        self.check_game()?;
        #[cfg(feature = "chaos")]
        require(
            self.physics
                .bodies
                .iter()
                .all(|body| body.profile.is_none()),
            "checkpoints do not yet support imported physics profiles",
        )?;
        #[cfg(feature = "chaos_cloth")]
        require(
            self.physics
                .constraints
                .cloths
                .iter()
                .all(|(_, cloth)| cloth.columns() != 0),
            "checkpoints do not yet support triangular cloth",
        )?;
        require(
            !self.course || scene.preset == Some(4),
            "wrong flight course",
        )?;
        require(
            self.actors.len()
                == scene.actors.len()
                    + self.projectiles.len()
                    + if self.gate.is_some() { 15 } else { 0 },
            "unexpected runtime actors",
        )?;
        for (a, base) in self.actors.iter().zip(&scene.actors) {
            require(
                a.id == base.id
                    && a.kind == base.kind
                    && a.body == base.body
                    && a.action == base.action
                    && a.shape == base.shape
                    && a.link == base.link
                    && a.group == base.group
                    && a.speed == base.speed
                    && a.amplitude == base.amplitude
                    && a.phase == base.phase
                    && a.axis == base.axis
                    && a.mass == base.mass
                    && a.friction == base.friction
                    && a.bounce == base.bounce,
                "actor layout changed since game creation",
            )?;
        }

        out.bool(self.course);
        out.word(self.projectiles.len() as u32);
        out.word(self.actors.len() as u32);
        let s = &self.state;
        out.word(s.collected);
        out.word(s.total);
        out.bool(s.completed);
        out.word(s.near_switch);
        out.bool(s.has_goal);
        out.scalar(s.time);
        out.word(s.thrown);
        out.word(s.events);
        out.scalar(self.time_remaining);
        out.scalar(self.throw_timer);
        out.vec(self.old_feet);
        out.bool(self.streamed_last_step);
        out.instant(self.finish_time)?;
        out.bool(self.last_impact.is_some());
        if let Some((p, value)) = self.last_impact {
            out.vec(p);
            out.scalar(value);
        }
        out.word(self.next_splash as u32);
        for entry in self.splashes {
            for n in entry {
                out.scalar(n);
            }
        }
        self.player.write_player(out, &self.physics)?;
        self.gallery.write_plates(out)?;
        out.bool(self.gate.is_some());
        if let Some(gate) = &self.gate {
            gate.write_gate(out)?;
        }
        for (i, a) in self.actors.iter().enumerate() {
            write_actor(out, a)?;
            out.bool(self.hidden[i]);
            for pose in [self.poses[i], self.previous[i], self.transforms[i]] {
                check_pose(pose)?;
                out.vec(pose.0);
                out.quat(pose.1);
            }
        }
        self.physics.write_physics(out)
    }

    pub(crate) fn read_game(
        r: &mut Reader<'_>,
        scene: &Scene,
        cover: &[Scatter],
    ) -> Result<(Self, Option<u64>)> {
        let course = r.bool()?;
        require(!course || scene.preset == Some(4), "wrong flight course")?;
        let pool = r.count(BALL_POOL)?;
        let count = r.count(MAX_RUNTIME_ACTORS)?;
        let mut game = Game::new(scene, cover, !course && scene.preset == Some(4));
        require(
            count == game.actors.len() + pool,
            "wrong runtime actor count",
        )?;
        for _ in 0..pool {
            game.throw_timer = 0.;
            game.throw();
        }
        require(
            game.projectiles.len() == pool,
            "could not recreate projectile pool",
        )?;
        let state = GameState {
            collected: r.word()?,
            total: r.word()?,
            completed: r.bool()?,
            near_switch: r.word()?,
            has_goal: r.bool()?,
            time: r.scalar()?,
            thrown: r.word()?,
            events: r.word()?,
        };
        require(
            state.total == game.state.total && state.has_goal == game.state.has_goal,
            "game objectives differ",
        )?;
        game.state = state;
        game.time_remaining = r.scalar()?;
        game.throw_timer = r.scalar()?;
        game.old_feet = r.vec()?;
        game.streamed_last_step = r.bool()?;
        game.finish_time = r.instant()?;
        game.last_impact = if r.bool()? {
            Some((r.vec()?, r.scalar()?))
        } else {
            None
        };
        game.next_splash = r.count(SPLASH_COUNT - 1)?;
        for entry in &mut game.splashes {
            for n in entry {
                *n = r.scalar()?;
            }
        }
        game.check_game()?;
        let support = game.player.read_player(r, &game.physics)?;
        game.gallery.read_plates(r, state.time)?;
        require(r.bool()? == game.gate.is_some(), "exit gate differs")?;
        if let Some(gate) = &mut game.gate {
            gate.read_gate(r, state.time)?;
        }
        for i in 0..count {
            read_actor(r, &mut game.actors[i])?;
            game.hidden[i] = r.bool()?;
            for pose in [
                &mut game.poses[i],
                &mut game.previous[i],
                &mut game.transforms[i],
            ] {
                *pose = (r.vec()?, r.quat()?);
                check_pose(*pose)?;
            }
        }
        game.physics.read_physics(r)?;
        Ok((game, support))
    }
}
