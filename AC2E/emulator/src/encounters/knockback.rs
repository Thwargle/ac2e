//! Creature movement after a target-relative impulse. Keep a walkable
//! projection below each airborne step so the existing evade path never
//! retraces samples through mid-air.
use super::{Actor, CreatureStep, Placement, expel_step, walk_clear};
use crate::{
    creature_motion::{MAX_UPDATE_DISTANCE, Profile},
    geometry::{Geometry, Occupancy},
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    velocity: [f32; 3],
    pub(super) support: Placement,
}

// CPhysicsObj::AddTargetedImpulse (7148 004E33D0). Expel has no separate
// lift or inverse-distance term in the reviewed records.
fn launch(source: Placement, victim: Placement, magnitude: f32) -> Option<[f32; 3]> {
    let d = source.offset_to(victim)?;
    let length = d[0].hypot(d[1]).hypot(d[2]);
    if length < 0.0002 || !magnitude.is_finite() || magnitude <= 0. {
        return None;
    }
    Some(d.map(|v| v * magnitude / length))
}

fn cap(v: [f32; 3], limit: f32) -> [f32; 3] {
    let speed = v[0].hypot(v[1]).hypot(v[2]);
    if speed > limit {
        v.map(|x| x * limit / speed)
    } else {
        v
    }
}

// UpdateMovementInternal (004E6FF0) uses v*dt + a*dt²/2 for
// displacement, then integrates velocity. No pursuit input during flight.
fn integrate(v: [f32; 3], dt: f32, body: Profile) -> ([f32; 3], [f32; 3]) {
    let [x, y, z] = v.map(|n| n * (1. - body.air_drag).powf(dt));
    let gravity = -9.8;
    (
        [x * dt, y * dt, (z + gravity * dt * 0.5) * dt],
        cap([x, y, z + gravity * dt], body.air_terminal),
    )
}

// The ground path is necessary for the return route, but cannot prove
// clearance above it. Check the body at its actual elevated position too.
fn clear_volume(world: &mut Geometry, from: Placement, to: Placement, body: Profile) -> bool {
    let Some(top) = to.translated([0., 0., body.height - 0.05]) else {
        return false;
    };
    if !world.clear(to, top, 0.05) {
        return false;
    }
    for [x, y] in [[0., 0.], [1., 0.], [-1., 0.], [0., 1.], [0., -1.]] {
        let d = [body.radius * x, body.radius * y, 0.];
        let (Some(a), Some(b)) = (from.translated(d), to.translated(d)) else {
            return false;
        };
        if !world.clear(a, b, body.height - 0.05) || !world.clear(a, b, body.height * 0.5) {
            return false;
        }
    }
    true
}

impl Actor {
    pub(super) fn knockback(
        &mut self,
        id: u64,
        from: Placement,
        impulse: Option<(Placement, f32)>,
        elapsed: f32,
        world: &mut Geometry,
        occupied: &Occupancy,
    ) -> Option<(Placement, CreatureStep)> {
        let body = self.movement;
        if !body.grounded || !body.air_gravity || body.air_terminal <= 0. {
            return None;
        }
        let start = impulse.and_then(|(caster, power)| launch(caster, from, power));
        let mut flight = match (start, self.flight) {
            (Some(v), existing) => Flight {
                velocity: cap(v, body.air_terminal),
                support: existing.map_or(from, |f| f.support),
            },
            (None, Some(f)) => f,
            _ => return None,
        };
        // A lethal hit cancels travel, but dropping the flight state here
        // would leave the loot container suspended above its support.
        if self.health == 0 {
            flight.velocity = [0., 0., flight.velocity[2].min(0.)];
        }
        let fresh = self.flight.is_none();
        if fresh && !world.contact(from) {
            return None;
        }
        let mut point = from;
        let mut remaining = if start.is_some() { 0.1 } else { elapsed };
        let mut landed = false;
        for _ in 0..128 {
            if remaining <= 0.000001 {
                break;
            }
            let [x, y, z] = flight.velocity;
            let dt = remaining.min(0.2 / (x.hypot(y).hypot(z) + 1.));
            let ([dx, dy, dz], velocity) = integrate(flight.velocity, dt, body);
            let floor = flight.support;
            let moving = dx.hypot(dy) > 0.0001;
            let next_floor = if moving {
                floor
                    .translated([dx, dy, 0.])
                    .filter(|_| self.route.len() < 4096)
                    .and_then(|p| walk_clear(Some(world), occupied, id, body, floor, p))
            } else {
                Some(floor)
            };
            // On wall contact stop horizontal travel, then fall in the last
            // verified column. Never push an actor into unloaded space.
            let Some(next_floor) = next_floor else {
                flight.velocity = [0., 0., z];
                continue;
            };
            let Some(mut next) = point.translated([dx, dy, dz]) else {
                break;
            };
            next.cell = next_floor.cell;
            if next.coordinates[2] <= next_floor.coordinates[2] + 0.001 {
                if fresh && point == from {
                    // No airtime on level ground. Keep the established
                    // contact displacement and collision checks.
                    let (caster, power) = impulse?;
                    return expel_step(
                        from,
                        caster,
                        power.min(body.air_terminal),
                        &mut self.route,
                        |a, b| walk_clear(Some(world), occupied, id, body, a, b),
                    )
                    .map(|to| (to, CreatureStep::Ground));
                }
                next = next_floor;
            }
            if from.distance(next).is_none_or(|d| d > MAX_UPDATE_DISTANCE) {
                break;
            }
            if !clear_volume(world, point, next, body)
                || !occupied.permits(id, point, next, body.radius, body.height)
            {
                if moving || z > 0. {
                    flight.velocity = [0., 0., z.min(0.)];
                    continue;
                }
                // A stationary descent uses the same checked column. If
                // temporarily occupied, retry without advancing through it.
                break;
            }
            if moving {
                self.route.push(floor);
            }
            point = next;
            flight.support = next_floor;
            flight.velocity = velocity;
            remaining -= dt;
            if point == next_floor {
                landed = true;
                break;
            }
        }
        if landed || point == flight.support {
            self.flight = None;
            return (!fresh || point != from).then_some((point, CreatureStep::Ground));
        }
        self.flight = Some(flight);
        let motion = if start.is_some() {
            CreatureStep::Launch(flight.velocity)
        } else {
            CreatureStep::Air
        };
        Some((point, motion))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_uses_three_axes_and_air_limits() {
        let start = Placement::HUMAN_START;
        assert!(launch(start, start, 10.).is_none());
        let level = start.translated([2., 0., 0.]).unwrap();
        assert_eq!(launch(start, level, 10.), Some([10., 0., 0.]));
        let elevated = start.translated([0., 3., 4.]).unwrap();
        let v = launch(start, elevated, 40.).unwrap();
        assert_eq!(v, [0., 24., 32.]);
        assert_eq!(cap(v, 15.), [0., 9., 12.]);
        let (delta, after) = integrate(v, 0.1, Profile::default());
        assert!((delta[2] - 3.151).abs() < 1e-5 && (after[2] - 31.02).abs() < 1e-5);
        let drag = Profile {
            air_drag: 0.5,
            ..Profile::default()
        };
        let (_, after) = integrate(v, 1., drag);
        assert_eq!(after[1], 12.);
        assert!((after[2] - 6.2).abs() < 1e-5);
    }
}
