//! Suspension state is visible immediately after load. The next fixed
//! tick casts fresh rays and rebuilds all contact Jacobians and impulses.
use super::{Drive, Physics, RayHit, Vehicle, VehicleConfig, Wheel};
use crate::{checkpoint::codec::*, constraints::check_body};
use std::collections::BTreeMap;

impl Wheel {
    fn check_wheel(&self, c: VehicleConfig) -> Result<()> {
        require(
            within(self.center, MAX_POSITION)
                && valid_q(self.rotation)
                && (0.0..=c.rest_length).contains(&self.compression)
                && (0.0..=1.0e15).contains(&self.load)
                && self.steer.abs() <= std::f32::consts::FRAC_PI_2
                && self.spin.abs() <= 1.0e10
                && (0.0..=std::f32::consts::TAU).contains(&self.angle),
            "invalid wheel pose or suspension state",
        )?;
        if let Some(hit) = self.contact {
            require(
                within(hit.point, MAX_POSITION)
                    && (0.999..=1.001).contains(&hit.normal.len2())
                    && (0.0..=c.rest_length + c.radius / 0.4).contains(&hit.distance),
                "invalid saved wheel contact",
            )?;
        }
        Ok(())
    }
}

impl Vehicle {
    pub(in crate::constraints) fn write_vehicle(
        &self,
        out: &mut Writer,
        world: &Physics,
    ) -> Result<()> {
        check_body(world, self.body)?;
        require(self.speed.abs() <= 1.0e8, "invalid vehicle speed")?;
        let c = self.config;
        c.validate()?;
        out.word(self.body as u32);
        for n in [
            c.track,
            c.wheelbase,
            c.mount_y,
            c.radius,
            c.rest_length,
            c.stiffness,
            c.damping,
            c.grip,
            c.drive_force,
            c.brake_force,
            c.max_speed,
            c.max_steer,
            self.input.throttle,
            self.input.brake,
            self.input.steer,
            self.speed,
        ] {
            out.scalar(n);
        }
        for wheel in &self.wheels {
            wheel.check_wheel(c)?;
            out.vec(wheel.center);
            out.quat(wheel.rotation);
            for n in [
                wheel.compression,
                wheel.load,
                wheel.steer,
                wheel.spin,
                wheel.angle,
            ] {
                out.scalar(n);
            }
            // An already evicted contact has no valid body until the next ray.
            if let Some(hit) = wheel.contact.filter(|h| h.body < world.bodies.len()) {
                if world.partition_bodies().contains(&hit.body) {
                    out.word(2);
                    out.tag(world.bodies[hit.body].support_tag());
                } else {
                    out.word(1);
                    out.word(hit.body as u32);
                }
                out.vec(hit.point);
                out.vec(hit.normal);
                out.scalar(hit.distance);
            } else {
                out.word(0);
            }
        }
        Ok(())
    }
}

impl Physics {
    pub(in crate::constraints) fn read_vehicle(
        &mut self,
        r: &mut Reader<'_>,
        supports: &mut Vec<(u32, usize, u64)>,
    ) -> Result<u32> {
        let body = r.word()? as usize;
        let config = VehicleConfig {
            track: r.scalar()?,
            wheelbase: r.scalar()?,
            mount_y: r.scalar()?,
            radius: r.scalar()?,
            rest_length: r.scalar()?,
            stiffness: r.scalar()?,
            damping: r.scalar()?,
            grip: r.scalar()?,
            drive_force: r.scalar()?,
            brake_force: r.scalar()?,
            max_speed: r.scalar()?,
            max_steer: r.scalar()?,
        };
        let input = Drive {
            throttle: r.scalar()?,
            brake: r.scalar()?,
            steer: r.scalar()?,
        };
        let id = self.add_vehicle(body, config)?;
        let vehicle = self.constraints.vehicles.get_mut(id).unwrap();
        vehicle.set_input(input)?;
        vehicle.speed = r.scalar()?;
        require(vehicle.speed.abs() <= 1.0e8, "invalid vehicle speed")?;
        for (i, wheel) in vehicle.wheels.iter_mut().enumerate() {
            wheel.center = r.vec()?;
            wheel.rotation = r.quat()?;
            wheel.compression = r.scalar()?;
            wheel.load = r.scalar()?;
            wheel.steer = r.scalar()?;
            wheel.spin = r.scalar()?;
            wheel.angle = r.scalar()?;
            let support = match r.word()? {
                0 => None,
                1 => {
                    let index = r.word()? as usize;
                    require(
                        index != body && index < self.bodies.len(),
                        "unknown wheel contact body",
                    )?;
                    Some(index)
                }
                2 => {
                    supports.push((id, i, r.tag()?));
                    Some(0) // resolved after the stream commits
                }
                _ => return Err("unknown wheel support type".into()),
            };
            wheel.contact = if let Some(body) = support {
                Some(RayHit {
                    body,
                    point: r.vec()?,
                    normal: r.vec()?,
                    distance: r.scalar()?,
                })
            } else {
                None
            };
            wheel.check_wheel(config)?;
        }
        Ok(id)
    }

    pub(crate) fn resolve_wheels(&mut self, supports: Vec<(u32, usize, u64)>) {
        if supports.is_empty() {
            return;
        }
        let mut keys: BTreeMap<_, _> = supports.iter().map(|&(_, _, key)| (key, None)).collect();
        for index in self.partition_bodies() {
            if let Some(entry) = keys.get_mut(&self.bodies[index].support_tag()) {
                entry.get_or_insert(index);
            }
        }
        for (id, i, key) in supports {
            let wheel = &mut self.constraints.vehicles.get_mut(id).unwrap().wheels[i];
            wheel.contact = wheel
                .contact
                .zip(keys[&key])
                .map(|(hit, body)| RayHit { body, ..hit });
        }
    }
}
